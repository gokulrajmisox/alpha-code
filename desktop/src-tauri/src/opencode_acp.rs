//! Official OpenCode Agent Client Protocol (ACP) adapter.
//!
//! Communicates strictly through the officially supported `opencode acp` JSON-RPC 2.0
//! stdio interface. Never reverse-engineers OpenCode authentication, never reads or
//! extracts private credentials, never bypasses free-tier limits, and never impersonates
//! the OpenCode client (`clientInfo.name = "alpha-code-desktop"`).
//!
//! `#![forbid(unsafe_code)]` preserved throughout.

use crate::logger::redact_secrets;
use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};

pub const OPENCODE_PROVIDER_ID: &str = "opencode-acp";
const MAX_STDERR_LINES: usize = 40;
const INIT_TIMEOUT_SECS: u64 = 25;
const REQUEST_TIMEOUT_SECS: u64 = 25;
const PERMISSION_TIMEOUT_SECS: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenCodeConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Running,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodeInstallInfo {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub install_guidance: Vec<String>,
    pub docs_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodeAuthMethod {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodeModelOption {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub source: String, // "config_options" | "legacy_models"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodeCapabilities {
    pub protocol_version: Option<u64>,
    pub load_session: bool,
    pub prompt_capabilities: Value,
    pub agent_name: Option<String>,
    pub agent_version: Option<String>,
}

impl Default for OpenCodeCapabilities {
    fn default() -> Self {
        Self {
            protocol_version: None,
            load_session: false,
            prompt_capabilities: json!({}),
            agent_name: None,
            agent_version: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodePermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: String, // "allow_once" | "allow_always" | "reject_once" | "reject_always" | ...
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodePermissionRequest {
    pub request_id: String,
    pub session_id: String,
    pub title: String,
    pub tool_kind: Option<String>,
    pub summary: String,
    pub options: Vec<OpenCodePermissionOption>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodeToolActivity {
    pub id: String,
    pub title: String,
    pub kind: Option<String>,
    pub status: String,
    pub detail: Option<String>,
    pub timestamp_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodePrefs {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub selected_model: Option<String>,
    #[serde(default)]
    pub session_map: HashMap<String, String>, // alpha_conversation_id -> opencode_session_id
}

impl Default for OpenCodePrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            selected_model: None,
            session_map: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenCodeStatusSnapshot {
    pub enabled: bool,
    pub install: OpenCodeInstallInfo,
    pub connection_state: OpenCodeConnectionState,
    pub auth_status: String, // "unknown" | "auth_required" | "authenticated" | "failed"
    pub auth_methods: Vec<OpenCodeAuthMethod>,
    pub auth_note: Option<String>,
    pub capabilities: OpenCodeCapabilities,
    pub model_config_option_id: Option<String>,
    pub available_models: Vec<OpenCodeModelOption>,
    pub selected_model: Option<String>,
    pub active_session_id: Option<String>,
    pub active_alpha_conversation_id: Option<String>,
    pub active_cwd: Option<String>,
    pub current_task: Option<String>,
    pub pending_permissions: Vec<OpenCodePermissionRequest>,
    pub recent_tools: Vec<OpenCodeToolActivity>,
    pub stderr_tail: Vec<String>,
    pub last_error: Option<String>,
    pub inference_owner: String,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct OpenCodeStreamEvent {
    pub kind: String, // "status" | "message_delta" | "thought_delta" | "tool_activity" | "plan" | "usage" | "permission_requested" | "permission_resolved" | "turn_finished" | "error"
    pub session_id: Option<String>,
    pub text: Option<String>,
    pub tool: Option<OpenCodeToolActivity>,
    pub permission: Option<OpenCodePermissionRequest>,
    pub payload: Value,
    pub timestamp_ms: i64,
}

#[derive(Clone, Debug)]
pub struct OpenCodePromptOutcome {
    pub session_id: String,
    pub stop_reason: String,
    pub output_text: String,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct OpenCodeError {
    pub code: Option<i64>,
    pub message: String,
    pub auth_required: bool,
}

impl std::fmt::Display for OpenCodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

fn prefs_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-opencode.json")
}

pub fn load_prefs(alpha_home: &Path) -> OpenCodePrefs {
    let Ok(raw) = fs::read_to_string(prefs_path(alpha_home)) else {
        return OpenCodePrefs::default();
    };
    serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn save_prefs(alpha_home: &Path, prefs: &OpenCodePrefs) -> Result<(), String> {
    write_json_atomic(&prefs_path(alpha_home), prefs)
}

pub fn install_guidance() -> Vec<String> {
    vec![
        "npm install -g opencode-ai".to_string(),
        "winget install SST.opencode".to_string(),
        "choco install opencode".to_string(),
        "opencode auth login".to_string(),
    ]
}

fn find_opencode_binary() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(windows) {
        &["opencode.exe", "opencode.cmd", "opencode"]
    } else {
        &["opencode"]
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in candidates {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let p = PathBuf::from(appdata).join("npm").join("opencode.cmd");
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(home) = dirs::home_dir() {
            for rel in [
                ".opencode/bin/opencode.exe",
                ".local/bin/opencode.exe",
                "scoop/shims/opencode.exe",
            ] {
                let p = home.join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn detect_opencode_cli() -> OpenCodeInstallInfo {
    let binary = find_opencode_binary();
    let version = binary.as_ref().and_then(|bin| {
        let mut cmd = std::process::Command::new(bin);
        cmd.arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let line = String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(64).collect::<String>());
        line
    });
    OpenCodeInstallInfo {
        installed: binary.is_some(),
        binary_path: binary.map(|p| p.display().to_string()),
        version,
        install_guidance: install_guidance(),
        docs_url: "https://opencode.ai/docs/acp/".to_string(),
    }
}

/// Only pass standard OS environment keys needed for OpenCode to locate its own official
/// config & auth store. Never pass ALPHA's keyring secrets or DATABASE_URL into the subprocess.
fn apply_scoped_env(cmd: &mut Command) {
    cmd.env_clear();
    let allow = [
        "PATH",
        "PATHEXT",
        "SYSTEMROOT",
        "WINDIR",
        "COMSPEC",
        "TEMP",
        "TMP",
        "HOME",
        "USERPROFILE",
        "HOMEDRIVE",
        "HOMEPATH",
        "APPDATA",
        "LOCALAPPDATA",
        "PROGRAMDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "LANG",
        "LC_ALL",
        "COLORTERM",
        "TERM",
    ];
    for key in allow {
        if let Some(val) = std::env::var_os(key) {
            cmd.env(key, val);
        }
    }
}

pub fn parse_models_from_session(result: &Value) -> (Option<String>, Vec<OpenCodeModelOption>, Option<String>) {
    let mut models = Vec::new();
    let mut config_opt_id = None;
    let mut current_model = None;

    // 1. Modern ACP `configOptions` (category: "model" or id: "model").
    if let Some(opts) = result.get("configOptions").and_then(Value::as_array) {
        for opt in opts {
            let category = opt.get("category").and_then(Value::as_str).unwrap_or("");
            let id = opt.get("id").and_then(Value::as_str).unwrap_or("");
            if category == "model" || id == "model" {
                config_opt_id = if id.is_empty() { None } else { Some(id.to_string()) };
                current_model = opt
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(choices) = opt.get("options").and_then(Value::as_array) {
                    for choice in choices {
                        // Support both flat options and grouped options ({ group, options: [...] }).
                        if let Some(sub) = choice.get("options").and_then(Value::as_array) {
                            for item in sub {
                                push_config_model(&mut models, item);
                            }
                        } else {
                            push_config_model(&mut models, choice);
                        }
                    }
                }
                break;
            }
        }
    }

    // 2. Legacy ACP `models.availableModels` / `models.currentModelId` fallback.
    if models.is_empty() {
        if let Some(mobj) = result.get("models").and_then(Value::as_object) {
            if current_model.is_none() {
                current_model = mobj
                    .get("currentModelId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
            if let Some(arr) = mobj.get("availableModels").and_then(Value::as_array) {
                for item in arr {
                    let mid = item
                        .get("modelId")
                        .or_else(|| item.get("id"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let Some(id) = mid {
                        let name = item
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or(id)
                            .to_string();
                        let desc = item
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        models.push(OpenCodeModelOption {
                            id: id.to_string(),
                            name,
                            description: desc,
                            source: "legacy_models".to_string(),
                        });
                    }
                }
            }
        }
    }

    (config_opt_id, models, current_model)
}

fn push_config_model(out: &mut Vec<OpenCodeModelOption>, item: &Value) {
    let val = item
        .get("value")
        .or_else(|| item.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(id) = val {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_string();
        let desc = item
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string);
        if !out.iter().any(|m| m.id == id) {
            out.push(OpenCodeModelOption {
                id: id.to_string(),
                name,
                description: desc,
                source: "config_options".to_string(),
            });
        }
    }
}

pub fn parse_auth_methods(init_result: &Value) -> Vec<OpenCodeAuthMethod> {
    init_result
        .get("authMethods")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    let id = v.get("id").and_then(Value::as_str)?.trim().to_string();
                    if id.is_empty() {
                        return None;
                    }
                    Some(OpenCodeAuthMethod {
                        id: id.clone(),
                        name: v
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or(&id)
                            .to_string(),
                        description: v
                            .get("description")
                            .and_then(Value::as_str)
                            .map(|s| redact_secrets(s)),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_permission_request(rpc_id: &Value, params: &Value) -> OpenCodePermissionRequest {
    let session_id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let tool = params.get("toolCall");
    let title = tool
        .and_then(|t| t.get("title"))
        .and_then(Value::as_str)
        .map(redact_secrets)
        .unwrap_or_else(|| "Sensitive action requested".to_string());
    let tool_kind = tool
        .and_then(|t| t.get("kind"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let summary = tool
        .and_then(|t| t.get("rawInput"))
        .map(|v| {
            let s = v.to_string();
            let clipped: String = s.chars().take(280).collect();
            redact_secrets(&clipped)
        })
        .unwrap_or_else(|| title.clone());
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|o| {
                    let option_id = o.get("optionId").and_then(Value::as_str)?.to_string();
                    let name = o
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or(&option_id)
                        .to_string();
                    let kind = o
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("allow_once")
                        .to_string();
                    Some(OpenCodePermissionOption {
                        option_id,
                        name,
                        kind,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    OpenCodePermissionRequest {
        request_id: match rpc_id {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => uuid::Uuid::new_v4().to_string(),
        },
        session_id,
        title,
        tool_kind,
        summary,
        options,
        created_at_ms: chrono::Utc::now().timestamp_millis(),
    }
}

struct ActiveTransport {
    child: Mutex<Option<Child>>,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, OpenCodeError>>>>>,
    permission_waiters: Arc<Mutex<HashMap<String, (Value, oneshot::Sender<Option<String>>)>>>,
    next_id: AtomicU64,
    active_prompt_id: Arc<Mutex<Option<u64>>>,
    stream_buf: Arc<Mutex<String>>,
    app_event_tx: Arc<Mutex<Option<AppHandle>>>,
}

impl ActiveTransport {
    async fn send_json(&self, value: &Value) -> Result<(), OpenCodeError> {
        let mut line = serde_json::to_string(value).map_err(|e| OpenCodeError {
            code: None,
            message: format!("JSON encode error: {e}"),
            auth_required: false,
        })?;
        line.push('\n');
        let mut stdin = self.stdin.lock().await;
        stdin.write_all(line.as_bytes()).await.map_err(|e| OpenCodeError {
            code: None,
            message: format!("OpenCode ACP stdin closed: {e}"),
            auth_required: false,
        })?;
        stdin.flush().await.map_err(|e| OpenCodeError {
            code: None,
            message: format!("OpenCode ACP flush failed: {e}"),
            auth_required: false,
        })
    }

    async fn send_notification(&self, method: &str, params: Value) -> Result<(), OpenCodeError> {
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }))
        .await
    }

    async fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, OpenCodeError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        if let Err(e) = self
            .send_json(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": params,
            }))
            .await
        {
            self.pending.lock().await.remove(&id);
            return Err(e);
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(OpenCodeError {
                code: None,
                message: "OpenCode ACP process terminated before responding.".to_string(),
                auth_required: false,
            }),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                let _ = self
                    .send_notification("$/cancel_request", json!({ "id": id }))
                    .await;
                Err(OpenCodeError {
                    code: Some(-32001),
                    message: format!("OpenCode ACP request '{method}' timed out after {}s.", timeout.as_secs()),
                    auth_required: false,
                })
            }
        }
    }
}

struct ManagerState {
    snapshot: OpenCodeStatusSnapshot,
    prefs: OpenCodePrefs,
    transport: Option<Arc<ActiveTransport>>,
    turn_busy: bool,
}

pub struct OpenCodeAcpManager {
    alpha_home: PathBuf,
    inner: Arc<Mutex<ManagerState>>,
}

impl OpenCodeAcpManager {
    pub fn new(alpha_home: PathBuf) -> Self {
        let prefs = load_prefs(&alpha_home);
        let install = detect_opencode_cli();
        let snapshot = OpenCodeStatusSnapshot {
            enabled: prefs.enabled,
            install,
            connection_state: OpenCodeConnectionState::Disconnected,
            auth_status: "unknown".to_string(),
            auth_methods: Vec::new(),
            auth_note: None,
            capabilities: OpenCodeCapabilities::default(),
            model_config_option_id: None,
            available_models: Vec::new(),
            selected_model: prefs.selected_model.clone(),
            active_session_id: None,
            active_alpha_conversation_id: None,
            active_cwd: None,
            current_task: None,
            pending_permissions: Vec::new(),
            recent_tools: Vec::new(),
            stderr_tail: Vec::new(),
            last_error: None,
            inference_owner: "OpenCode ACP (OpenCode-managed inference)".to_string(),
            updated_at_ms: chrono::Utc::now().timestamp_millis(),
        };
        Self {
            alpha_home,
            inner: Arc::new(Mutex::new(ManagerState {
                snapshot,
                prefs,
                transport: None,
                turn_busy: false,
            })),
        }
    }

    fn emit_event(app: Option<&AppHandle>, ev: OpenCodeStreamEvent) {
        if let Some(handle) = app {
            let _ = handle.emit("alpha://opencode-event", ev);
        }
    }

    fn emit_status(app: Option<&AppHandle>, snap: &OpenCodeStatusSnapshot) {
        Self::emit_event(
            app,
            OpenCodeStreamEvent {
                kind: "status".to_string(),
                session_id: snap.active_session_id.clone(),
                text: None,
                tool: None,
                permission: None,
                payload: serde_json::to_value(snap).unwrap_or(Value::Null),
                timestamp_ms: snap.updated_at_ms,
            },
        );
    }

    pub async fn status(&self, refresh_cli: bool) -> OpenCodeStatusSnapshot {
        let install_opt = if refresh_cli {
            Some(detect_opencode_cli())
        } else {
            None
        };
        let mut g = self.inner.lock().await;
        if let Some(inst) = install_opt {
            g.snapshot.install = inst;
        }
        g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
        g.snapshot.clone()
    }

    pub async fn set_enabled(
        &self,
        enabled: bool,
        app: Option<&AppHandle>,
    ) -> Result<OpenCodeStatusSnapshot, String> {
        let snap = {
            let mut g = self.inner.lock().await;
            g.prefs.enabled = enabled;
            g.snapshot.enabled = enabled;
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            save_prefs(&self.alpha_home, &g.prefs)?;
            g.snapshot.clone()
        };
        Self::emit_status(app, &snap);
        Ok(snap)
    }

    /// Connect using the detected official `opencode` binary (`opencode acp`).
    pub async fn connect(
        &self,
        cwd: Option<PathBuf>,
        app: Option<AppHandle>,
    ) -> Result<OpenCodeStatusSnapshot, String> {
        let install = detect_opencode_cli();
        let Some(bin) = install.binary_path.as_deref().map(PathBuf::from) else {
            let mut g = self.inner.lock().await;
            g.snapshot.install = install;
            g.snapshot.connection_state = OpenCodeConnectionState::Error;
            g.snapshot.last_error = Some(
                "OpenCode CLI was not found on PATH. Install it via `npm install -g opencode-ai` or see https://opencode.ai/docs/acp/."
                    .to_string(),
            );
            let snap = g.snapshot.clone();
            Self::emit_status(app.as_ref(), &snap);
            return Err(snap.last_error.unwrap_or_default());
        };
        let workdir = cwd
            .filter(|p| p.is_dir())
            .or_else(|| dirs::home_dir())
            .ok_or_else(|| "Working directory does not exist.".to_string())?;
        self.connect_with_program(
            &bin,
            &[
                "acp".to_string(),
                "--cwd".to_string(),
                workdir.display().to_string(),
            ],
            &workdir,
            app,
            Some(install),
        )
        .await
    }

    /// Spawn a validated ACP stdio command (`opencode acp` in production, mock peer in tests).
    pub async fn connect_with_program(
        &self,
        program: &Path,
        args: &[String],
        cwd: &Path,
        app: Option<AppHandle>,
        install_override: Option<OpenCodeInstallInfo>,
    ) -> Result<OpenCodeStatusSnapshot, String> {
        if !cwd.is_dir() {
            return Err(format!("Working directory does not exist: {}", cwd.display()));
        }
        // Disconnect any prior transport cleanly first.
        self.disconnect(app.as_ref()).await;

        {
            let mut g = self.inner.lock().await;
            if let Some(inst) = install_override {
                g.snapshot.install = inst;
            }
            g.snapshot.connection_state = OpenCodeConnectionState::Connecting;
            g.snapshot.last_error = None;
            g.snapshot.active_cwd = Some(cwd.display().to_string());
            g.snapshot.stderr_tail.clear();
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            Self::emit_status(app.as_ref(), &g.snapshot);
        }

        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_scoped_env(&mut cmd);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn().map_err(|e| {
            format!("Failed to start OpenCode ACP process ({}): {e}", program.display())
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to attach stdin to OpenCode ACP.".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to attach stdout to OpenCode ACP.".to_string())?;
        let stderr = child.stderr.take();

        let transport = Arc::new(ActiveTransport {
            child: Mutex::new(Some(child)),
            stdin: Arc::new(Mutex::new(stdin)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            permission_waiters: Arc::new(Mutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
            active_prompt_id: Arc::new(Mutex::new(None)),
            stream_buf: Arc::new(Mutex::new(String::new())),
            app_event_tx: Arc::new(Mutex::new(app.clone())),
        });

        // Stderr reader (secret-redacted bounded tail)
        if let Some(err_stream) = stderr {
            let inner_err = Arc::clone(&self.inner);
            let app_err = app.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err_stream).lines();
                while let Ok(Some(raw)) = lines.next_line().await {
                    let clean = redact_secrets(raw.trim());
                    if clean.is_empty() {
                        continue;
                    }
                    let mut g = inner_err.lock().await;
                    if g.snapshot.stderr_tail.len() >= MAX_STDERR_LINES {
                        g.snapshot.stderr_tail.remove(0);
                    }
                    g.snapshot.stderr_tail.push(clean);
                    g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                    let _ = &app_err;
                }
            });
        }

        // Stdout JSON-RPC 2.0 NDJSON reader
        let inner_rd = Arc::clone(&self.inner);
        let tr_rd = Arc::clone(&transport);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(raw)) = lines.next_line().await {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                Self::handle_incoming_message(&inner_rd, &tr_rd, msg).await;
            }
            // EOF: subprocess exited or crashed — fail all pending waiters honestly.
            let mut pending = tr_rd.pending.lock().await;
            for (_, tx) in pending.drain() {
                let _ = tx.send(Err(OpenCodeError {
                    code: None,
                    message: "OpenCode ACP subprocess exited unexpectedly.".to_string(),
                    auth_required: false,
                }));
            }
            drop(pending);
            let mut perms = tr_rd.permission_waiters.lock().await;
            perms.clear();
            drop(perms);

            let (app_opt, snap_opt) = {
                let mut g = inner_rd.lock().await;
                let still_mine = g
                    .transport
                    .as_ref()
                    .is_some_and(|t| Arc::ptr_eq(t, &tr_rd));
                if still_mine {
                    g.transport = None;
                    g.turn_busy = false;
                    g.snapshot.pending_permissions.clear();
                    if g.snapshot.connection_state != OpenCodeConnectionState::Disconnected {
                        let has_db_mismatch = g
                            .snapshot
                            .stderr_tail
                            .iter()
                            .any(|l| l.to_ascii_lowercase().contains("no session table"));
                        g.snapshot.connection_state = if has_db_mismatch {
                            OpenCodeConnectionState::Error
                        } else {
                            OpenCodeConnectionState::Disconnected
                        };
                        g.snapshot.current_task = None;
                        g.snapshot.last_error = Some(if has_db_mismatch {
                            "OpenCode failed to start because your existing opencode.db has an incompatible legacy schema (no session table). Back up and move ~/.local/share/opencode/opencode.db (or run with a fresh XDG_DATA_HOME), then reconnect.".to_string()
                        } else {
                            "OpenCode ACP process closed. Reconnect to resume.".to_string()
                        });
                    }
                    g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                    let a = tr_rd.app_event_tx.lock().await.clone();
                    (a, Some(g.snapshot.clone()))
                } else {
                    (None, None)
                }
            };
            if let Some(snap) = snap_opt {
                Self::emit_status(app_opt.as_ref(), &snap);
            }
        });

        {
            let mut g = self.inner.lock().await;
            g.transport = Some(Arc::clone(&transport));
        }

        // Send official ACP `initialize` handshake (never impersonate OpenCode).
        let init_res = transport
            .call(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": { "readTextFile": false, "writeTextFile": false },
                        "terminal": false
                    },
                    "clientInfo": {
                        "name": "alpha-code-desktop",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
                Duration::from_secs(INIT_TIMEOUT_SECS),
            )
            .await;

        match init_res {
            Ok(val) => {
                let auth_methods = parse_auth_methods(&val);
                let agent_caps = val.get("agentCapabilities").unwrap_or(&Value::Null);
                let caps = OpenCodeCapabilities {
                    protocol_version: val.get("protocolVersion").and_then(Value::as_u64),
                    load_session: agent_caps
                        .get("loadSession")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    prompt_capabilities: agent_caps
                        .get("promptCapabilities")
                        .cloned()
                        .unwrap_or_else(|| json!({})),
                    agent_name: val
                        .pointer("/agentInfo/name")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    agent_version: val
                        .pointer("/agentInfo/version")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                };
                let snap = {
                    let mut g = self.inner.lock().await;
                    g.snapshot.connection_state = OpenCodeConnectionState::Connected;
                    g.snapshot.capabilities = caps;
                    g.snapshot.auth_methods = auth_methods;
                    g.snapshot.last_error = None;
                    g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                    g.snapshot.clone()
                };
                Self::emit_status(app.as_ref(), &snap);
                Ok(snap)
            }
            Err(e) => {
                let db_hint = {
                    let g = self.inner.lock().await;
                    g.snapshot
                        .stderr_tail
                        .iter()
                        .any(|l| l.to_ascii_lowercase().contains("no session table"))
                };
                self.disconnect(app.as_ref()).await;
                let mut g = self.inner.lock().await;
                g.snapshot.connection_state = OpenCodeConnectionState::Error;
                g.snapshot.last_error = Some(if db_hint {
                    "OpenCode failed to initialize because ~/.local/share/opencode/opencode.db uses an incompatible legacy schema (no session table). Back up and move that database file, then reconnect.".to_string()
                } else {
                    redact_secrets(&e.message)
                });
                let snap = g.snapshot.clone();
                Self::emit_status(app.as_ref(), &snap);
                Err(snap.last_error.unwrap_or_else(|| e.message))
            }
        }
    }

    async fn handle_incoming_message(
        inner: &Arc<Mutex<ManagerState>>,
        transport: &Arc<ActiveTransport>,
        msg: Value,
    ) {
        let app_opt = transport.app_event_tx.lock().await.clone();

        // 1. Response to an outgoing client request (`id` present, no `method`).
        if msg.get("method").is_none() {
            if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                if let Some(tx) = transport.pending.lock().await.remove(&id) {
                    if let Some(err) = msg.get("error") {
                        let code = err.get("code").and_then(Value::as_i64);
                        let raw_msg = err
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("ACP error");
                        let auth_req = code == Some(-32000)
                            || raw_msg.to_ascii_lowercase().contains("auth");
                        let _ = tx.send(Err(OpenCodeError {
                            code,
                            message: redact_secrets(raw_msg),
                            auth_required: auth_req,
                        }));
                    } else {
                        let _ = tx.send(Ok(msg.get("result").cloned().unwrap_or(Value::Null)));
                    }
                }
            }
            return;
        }

        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        // 2. Agent -> Client reverse request: `session/request_permission`.
        if method == "session/request_permission" {
            if let Some(rpc_id) = msg.get("id").cloned() {
                let req = parse_permission_request(&rpc_id, &params);
                let (tx, rx) = oneshot::channel::<Option<String>>();
                transport
                    .permission_waiters
                    .lock()
                    .await
                    .insert(req.request_id.clone(), (rpc_id.clone(), tx));
                {
                    let mut g = inner.lock().await;
                    g.snapshot.pending_permissions.push(req.clone());
                    g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                }
                Self::emit_event(
                    app_opt.as_ref(),
                    OpenCodeStreamEvent {
                        kind: "permission_requested".to_string(),
                        session_id: Some(req.session_id.clone()),
                        text: Some(req.title.clone()),
                        tool: None,
                        permission: Some(req.clone()),
                        payload: json!({ "request_id": req.request_id }),
                        timestamp_ms: req.created_at_ms,
                    },
                );

                // Wait for explicit user approval/denial in a background task so stdout reading never blocks.
                let inner_p = Arc::clone(inner);
                let tr_p = Arc::clone(transport);
                let req_id = req.request_id.clone();
                tokio::spawn(async move {
                    let chosen = match tokio::time::timeout(
                        Duration::from_secs(PERMISSION_TIMEOUT_SECS),
                        rx,
                    )
                    .await
                    {
                        Ok(Ok(opt)) => opt,
                        _ => None,
                    };
                    tr_p.permission_waiters.lock().await.remove(&req_id);
                    {
                        let mut g = inner_p.lock().await;
                        g.snapshot.pending_permissions.retain(|p| p.request_id != req_id);
                        g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                    }
                    let outcome = match chosen {
                        Some(option_id) => json!({ "outcome": "selected", "optionId": option_id }),
                        None => json!({ "outcome": "cancelled" }),
                    };
                    let _ = tr_p
                        .send_json(&json!({
                            "jsonrpc": "2.0",
                            "id": rpc_id,
                            "result": { "outcome": outcome }
                        }))
                        .await;
                    let a = tr_p.app_event_tx.lock().await.clone();
                    Self::emit_event(
                        a.as_ref(),
                        OpenCodeStreamEvent {
                            kind: "permission_resolved".to_string(),
                            session_id: None,
                            text: None,
                            tool: None,
                            permission: None,
                            payload: json!({ "request_id": req_id, "outcome": outcome }),
                            timestamp_ms: chrono::Utc::now().timestamp_millis(),
                        },
                    );
                });
                return;
            }
        }

        // 3. Unknown reverse request: fail honestly with JSON-RPC MethodNotFound.
        if let Some(rpc_id) = msg.get("id").cloned() {
            let _ = transport
                .send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32601, "message": format!("Unsupported client method: {method}") }
                }))
                .await;
            return;
        }

        // 4. Streaming notification: `session/update`.
        if method == "session/update" {
            let session_id = params
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let update = params.get("update").unwrap_or(&Value::Null);
            let u_kind = update
                .get("sessionUpdate")
                .and_then(Value::as_str)
                .unwrap_or("");
            let ts = chrono::Utc::now().timestamp_millis();

            match u_kind {
                "agent_message_chunk" => {
                    let chunk = update
                        .pointer("/content/text")
                        .or_else(|| update.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !chunk.is_empty() {
                        let safe = redact_secrets(chunk);
                        transport.stream_buf.lock().await.push_str(&safe);
                        Self::emit_event(
                            app_opt.as_ref(),
                            OpenCodeStreamEvent {
                                kind: "message_delta".to_string(),
                                session_id,
                                text: Some(safe),
                                tool: None,
                                permission: None,
                                payload: Value::Null,
                                timestamp_ms: ts,
                            },
                        );
                    }
                }
                "agent_thought_chunk" => {
                    let chunk = update
                        .pointer("/content/text")
                        .or_else(|| update.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !chunk.is_empty() {
                        Self::emit_event(
                            app_opt.as_ref(),
                            OpenCodeStreamEvent {
                                kind: "thought_delta".to_string(),
                                session_id,
                                text: Some(redact_secrets(chunk)),
                                tool: None,
                                permission: None,
                                payload: Value::Null,
                                timestamp_ms: ts,
                            },
                        );
                    }
                }
                "tool_call" | "tool_call_update" => {
                    let id = update
                        .get("toolCallId")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_string();
                    let title = update
                        .get("title")
                        .and_then(Value::as_str)
                        .map(redact_secrets)
                        .unwrap_or_else(|| id.clone());
                    let kind = update
                        .get("kind")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let status = update
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("in_progress")
                        .to_string();
                    let detail = update
                        .get("rawOutput")
                        .or_else(|| update.get("content"))
                        .map(|v| redact_secrets(&v.to_string().chars().take(240).collect::<String>()));
                    let activity = OpenCodeToolActivity {
                        id: id.clone(),
                        title,
                        kind,
                        status,
                        detail,
                        timestamp_ms: ts,
                    };
                    {
                        let mut g = inner.lock().await;
                        if let Some(pos) = g.snapshot.recent_tools.iter().position(|t| t.id == id) {
                            g.snapshot.recent_tools[pos] = activity.clone();
                        } else {
                            g.snapshot.recent_tools.insert(0, activity.clone());
                            g.snapshot.recent_tools.truncate(20);
                        }
                        g.snapshot.updated_at_ms = ts;
                    }
                    Self::emit_event(
                        app_opt.as_ref(),
                        OpenCodeStreamEvent {
                            kind: "tool_activity".to_string(),
                            session_id,
                            text: Some(activity.title.clone()),
                            tool: Some(activity),
                            permission: None,
                            payload: Value::Null,
                            timestamp_ms: ts,
                        },
                    );
                }
                "config_option_update" => {
                    let (opt_id, models, current) = parse_models_from_session(update);
                    if !models.is_empty() {
                        let mut g = inner.lock().await;
                        g.snapshot.model_config_option_id = opt_id;
                        g.snapshot.available_models = models;
                        if current.is_some() {
                            g.snapshot.selected_model = current;
                        }
                        g.snapshot.updated_at_ms = ts;
                        Self::emit_status(app_opt.as_ref(), &g.snapshot);
                    }
                }
                "plan" | "usage_update" => {
                    Self::emit_event(
                        app_opt.as_ref(),
                        OpenCodeStreamEvent {
                            kind: u_kind.to_string(),
                            session_id,
                            text: None,
                            tool: None,
                            permission: None,
                            payload: update.clone(),
                            timestamp_ms: ts,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    pub async fn authenticate(
        &self,
        method_id: &str,
        app: Option<&AppHandle>,
    ) -> Result<OpenCodeStatusSnapshot, String> {
        let tr = {
            let g = self.inner.lock().await;
            g.transport
                .clone()
                .ok_or_else(|| "OpenCode ACP is not connected. Connect first.".to_string())?
        };
        let res = tr
            .call(
                "authenticate",
                json!({ "methodId": method_id.trim() }),
                Duration::from_secs(30),
            )
            .await;
        let mut g = self.inner.lock().await;
        match res {
            Ok(_) => {
                g.snapshot.auth_status = "authenticated".to_string();
                g.snapshot.auth_note = Some(format!("Authenticated via official method '{method_id}'."));
                g.snapshot.last_error = None;
                g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                let snap = g.snapshot.clone();
                Self::emit_status(app, &snap);
                Ok(snap)
            }
            Err(e) => {
                g.snapshot.auth_status = "failed".to_string();
                g.snapshot.auth_note = Some(redact_secrets(&e.message));
                g.snapshot.last_error = Some(redact_secrets(&e.message));
                g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
                let snap = g.snapshot.clone();
                Self::emit_status(app, &snap);
                Err(e.message)
            }
        }
    }

    pub async fn ensure_session(
        &self,
        cwd: &Path,
        alpha_conversation_id: Option<&str>,
        force_new: bool,
        app: Option<&AppHandle>,
    ) -> Result<OpenCodeStatusSnapshot, String> {
        if !cwd.is_dir() {
            return Err(format!("Working directory does not exist: {}", cwd.display()));
        }
        let (tr, can_load, mapped_session) = {
            let g = self.inner.lock().await;
            let tr = g
                .transport
                .clone()
                .ok_or_else(|| "OpenCode ACP is not connected. Connect first.".to_string())?;
            let mapped = alpha_conversation_id.and_then(|cid| g.prefs.session_map.get(cid).cloned());
            (tr, g.snapshot.capabilities.load_session, mapped)
        };

        let mut loaded_id: Option<String> = None;
        let mut result_val: Option<Value> = None;

        if !force_new && can_load {
            if let Some(prev_sid) = mapped_session {
                if let Ok(val) = tr
                    .call(
                        "session/load",
                        json!({
                            "sessionId": prev_sid,
                            "cwd": cwd.display().to_string(),
                            "mcpServers": []
                        }),
                        Duration::from_secs(REQUEST_TIMEOUT_SECS),
                    )
                    .await
                {
                    loaded_id = Some(prev_sid);
                    result_val = Some(val);
                }
            }
        }

        let res = match result_val {
            Some(v) => v,
            None => tr
                .call(
                    "session/new",
                    json!({
                        "cwd": cwd.display().to_string(),
                        "mcpServers": []
                    }),
                    Duration::from_secs(REQUEST_TIMEOUT_SECS),
                )
                .await
                .map_err(|e| {
                    if e.auth_required {
                        format!("OpenCode requires authentication: {}. Run `opencode auth login` or authenticate in Settings → Agents.", e.message)
                    } else {
                        e.message
                    }
                })?,
        };

        let sid = loaded_id
            .or_else(|| res.get("sessionId").and_then(Value::as_str).map(str::to_string))
            .ok_or_else(|| "OpenCode ACP session/new did not return a sessionId.".to_string())?;
        let (opt_id, models, current_model) = parse_models_from_session(&res);

        let snap = {
            let mut g = self.inner.lock().await;
            g.snapshot.active_session_id = Some(sid.clone());
            g.snapshot.active_cwd = Some(cwd.display().to_string());
            g.snapshot.auth_status = "authenticated".to_string();
            if !models.is_empty() {
                g.snapshot.model_config_option_id = opt_id;
                g.snapshot.available_models = models;
            }
            if let Some(cm) = current_model {
                g.snapshot.selected_model = Some(cm);
            }
            if let Some(cid) = alpha_conversation_id {
                g.snapshot.active_alpha_conversation_id = Some(cid.to_string());
                g.prefs.session_map.insert(cid.to_string(), sid);
                let _ = save_prefs(&self.alpha_home, &g.prefs);
            }
            g.snapshot.last_error = None;
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.snapshot.clone()
        };
        Self::emit_status(app, &snap);
        Ok(snap)
    }

    pub async fn select_model(
        &self,
        model_id: &str,
        app: Option<&AppHandle>,
    ) -> Result<OpenCodeStatusSnapshot, String> {
        let clean = model_id.trim().to_string();
        if clean.is_empty() {
            return Err("Model ID cannot be empty.".to_string());
        }
        let (tr, sid_opt, opt_id_opt) = {
            let g = self.inner.lock().await;
            (
                g.transport.clone(),
                g.snapshot.active_session_id.clone(),
                g.snapshot.model_config_option_id.clone(),
            )
        };
        if let (Some(tr), Some(sid)) = (tr, sid_opt) {
            let set_res = if let Some(opt_id) = opt_id_opt {
                tr.call(
                    "session/set_config_option",
                    json!({ "sessionId": sid, "configId": opt_id, "value": clean }),
                    Duration::from_secs(REQUEST_TIMEOUT_SECS),
                )
                .await
            } else {
                tr.call(
                    "session/set_model",
                    json!({ "sessionId": sid, "modelId": clean }),
                    Duration::from_secs(REQUEST_TIMEOUT_SECS),
                )
                .await
            };
            if let Err(e) = set_res {
                // Retry legacy method only if modern config option method is unsupported (-32601).
                if e.code == Some(-32601) {
                    tr.call(
                        "session/set_model",
                        json!({ "sessionId": sid, "modelId": clean }),
                        Duration::from_secs(REQUEST_TIMEOUT_SECS),
                    )
                    .await
                    .map_err(|e2| e2.message)?;
                } else {
                    return Err(e.message);
                }
            }
        }
        let snap = {
            let mut g = self.inner.lock().await;
            g.prefs.selected_model = Some(clean.clone());
            g.snapshot.selected_model = Some(clean);
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            save_prefs(&self.alpha_home, &g.prefs)?;
            g.snapshot.clone()
        };
        Self::emit_status(app, &snap);
        Ok(snap)
    }

    pub async fn run_prompt(
        &self,
        prompt: &str,
        cwd: &Path,
        alpha_conversation_id: Option<&str>,
        requested_model: Option<&str>,
        timeout: Duration,
        app: Option<&AppHandle>,
    ) -> Result<OpenCodePromptOutcome, String> {
        // Prevent concurrent overlapping turns from corrupting a session stream.
        {
            let mut g = self.inner.lock().await;
            if g.turn_busy {
                return Err("OpenCode ACP is already executing a task in the active session. Wait or cancel it first.".to_string());
            }
            g.turn_busy = true;
            g.snapshot.connection_state = OpenCodeConnectionState::Running;
            g.snapshot.current_task = Some(prompt.chars().take(90).collect());
            g.snapshot.last_error = None;
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            Self::emit_status(app, &g.snapshot);
        }

        let result = self
            .run_prompt_inner(prompt, cwd, alpha_conversation_id, requested_model, timeout, app)
            .await;

        let snap = {
            let mut g = self.inner.lock().await;
            g.turn_busy = false;
            g.snapshot.current_task = None;
            if g.transport.is_some() {
                g.snapshot.connection_state = OpenCodeConnectionState::Connected;
            }
            if let Err(ref e) = result {
                g.snapshot.last_error = Some(redact_secrets(e));
            }
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.snapshot.clone()
        };
        Self::emit_status(app, &snap);
        result
    }

    async fn run_prompt_inner(
        &self,
        prompt: &str,
        cwd: &Path,
        alpha_conversation_id: Option<&str>,
        requested_model: Option<&str>,
        timeout: Duration,
        app: Option<&AppHandle>,
    ) -> Result<OpenCodePromptOutcome, String> {
        let need_session = {
            let g = self.inner.lock().await;
            g.snapshot.active_session_id.is_none()
                || (alpha_conversation_id.is_some()
                    && g.snapshot.active_alpha_conversation_id.as_deref() != alpha_conversation_id)
                || g.snapshot.active_cwd.as_deref() != Some(&cwd.display().to_string())
        };
        if need_session {
            self.ensure_session(cwd, alpha_conversation_id, false, app).await?;
        }
        if let Some(mid) = requested_model.filter(|m| !m.trim().is_empty()) {
            let cur = self.inner.lock().await.snapshot.selected_model.clone();
            if cur.as_deref() != Some(mid.trim()) {
                let _ = self.select_model(mid, app).await;
            }
        }

        let (tr, sid) = {
            let g = self.inner.lock().await;
            let tr = g
                .transport
                .clone()
                .ok_or_else(|| "OpenCode ACP disconnected.".to_string())?;
            let sid = g
                .snapshot
                .active_session_id
                .clone()
                .ok_or_else(|| "No active OpenCode session.".to_string())?;
            (tr, sid)
        };
        tr.stream_buf.lock().await.clear();

        let id = tr.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        tr.pending.lock().await.insert(id, tx);
        *tr.active_prompt_id.lock().await = Some(id);

        if let Err(e) = tr
            .send_json(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "session/prompt",
                "params": {
                    "sessionId": sid,
                    "prompt": [{ "type": "text", "text": prompt }]
                }
            }))
            .await
        {
            tr.pending.lock().await.remove(&id);
            *tr.active_prompt_id.lock().await = None;
            return Err(e.message);
        }

        let waited = tokio::time::timeout(timeout, rx).await;
        *tr.active_prompt_id.lock().await = None;
        let output_text = tr.stream_buf.lock().await.clone();

        match waited {
            Ok(Ok(Ok(val))) => {
                let stop_reason = val
                    .get("stopReason")
                    .and_then(Value::as_str)
                    .unwrap_or("end_turn")
                    .to_string();
                let cancelled = stop_reason == "cancelled";
                Self::emit_event(
                    app,
                    OpenCodeStreamEvent {
                        kind: "turn_finished".to_string(),
                        session_id: Some(sid.clone()),
                        text: Some(output_text.clone()),
                        tool: None,
                        permission: None,
                        payload: json!({ "stopReason": stop_reason }),
                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                    },
                );
                Ok(OpenCodePromptOutcome {
                    session_id: sid,
                    stop_reason,
                    output_text,
                    cancelled,
                })
            }
            Ok(Ok(Err(e))) if e.code == Some(-32800) => Ok(OpenCodePromptOutcome {
                session_id: sid,
                stop_reason: "cancelled".to_string(),
                output_text,
                cancelled: true,
            }),
            Ok(Ok(Err(e))) => {
                if e.auth_required {
                    let mut g = self.inner.lock().await;
                    g.snapshot.auth_status = "auth_required".to_string();
                }
                Err(e.message)
            }
            Ok(Err(_)) => Err("OpenCode ACP subprocess crashed during execution.".to_string()),
            Err(_) => {
                let _ = self.cancel_active_task(app).await;
                Err(format!("OpenCode ACP prompt timed out after {}s.", timeout.as_secs()))
            }
        }
    }

    pub async fn cancel_active_task(&self, app: Option<&AppHandle>) -> Result<(), String> {
        let (tr, sid_opt) = {
            let g = self.inner.lock().await;
            (g.transport.clone(), g.snapshot.active_session_id.clone())
        };
        let Some(tr) = tr else {
            return Ok(());
        };
        if let Some(sid) = sid_opt {
            let _ = tr
                .send_notification("session/cancel", json!({ "sessionId": sid }))
                .await;
        }
        if let Some(pid) = *tr.active_prompt_id.lock().await {
            let _ = tr
                .send_notification("$/cancel_request", json!({ "id": pid }))
                .await;
        }
        // Fail-safe: resolve any waiting permission prompts as cancelled immediately.
        let waiters: Vec<(String, oneshot::Sender<Option<String>>)> = tr
            .permission_waiters
            .lock()
            .await
            .drain()
            .map(|(k, (_, tx))| (k, tx))
            .collect();
        for (_, tx) in waiters {
            let _ = tx.send(None);
        }
        let snap = {
            let mut g = self.inner.lock().await;
            g.snapshot.pending_permissions.clear();
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.snapshot.clone()
        };
        Self::emit_status(app, &snap);
        Ok(())
    }

    pub async fn respond_permission(
        &self,
        request_id: &str,
        option_id: Option<String>,
    ) -> Result<bool, String> {
        let tr = {
            let g = self.inner.lock().await;
            g.transport
                .clone()
                .ok_or_else(|| "OpenCode ACP is not connected.".to_string())?
        };
        let entry = tr.permission_waiters.lock().await.remove(request_id);
        if let Some((_, tx)) = entry {
            let _ = tx.send(option_id);
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn disconnect(&self, app: Option<&AppHandle>) {
        let tr_opt = {
            let mut g = self.inner.lock().await;
            g.turn_busy = false;
            g.snapshot.connection_state = OpenCodeConnectionState::Disconnected;
            g.snapshot.active_session_id = None;
            g.snapshot.current_task = None;
            g.snapshot.pending_permissions.clear();
            g.snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
            g.transport.take()
        };
        if let Some(tr) = tr_opt {
            let mut pending = tr.pending.lock().await;
            for (_, tx) in pending.drain() {
                let _ = tx.send(Err(OpenCodeError {
                    code: Some(-32800),
                    message: "Disconnected by user.".to_string(),
                    auth_required: false,
                }));
            }
            drop(pending);
            tr.permission_waiters.lock().await.clear();
            let child_opt = tr.child.lock().await.take();
            if let Some(mut child) = child_opt {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
        }
        let snap = self.inner.lock().await.snapshot.clone();
        Self::emit_status(app, &snap);
    }

    pub fn launch_official_auth_login(&self) -> Result<String, String> {
        let Some(bin) = find_opencode_binary() else {
            return Err(
                "OpenCode CLI is not installed. Install it via `npm install -g opencode-ai` first."
                    .to_string(),
            );
        };
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let escaped = bin.display().to_string().replace('\'', "''");
            std::process::Command::new("powershell.exe")
                .args([
                    "-NoExit",
                    "-Command",
                    &format!("& '{escaped}' auth login"),
                ])
                .creation_flags(0x0000_0010) // CREATE_NEW_CONSOLE
                .spawn()
                .map_err(|e| format!("Could not open terminal for OpenCode login: {e}"))?;
        }
        #[cfg(not(target_os = "windows"))]
        {
            std::process::Command::new(bin)
                .args(["auth", "login"])
                .spawn()
                .map_err(|e| format!("Could not run `opencode auth login`: {e}"))?;
        }
        Ok("Opened official `opencode auth login` in a separate terminal. ALPHA never reads or stores your OpenCode credentials.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_mock_acp_script(dir: &Path) -> PathBuf {
        let script = dir.join("mock_acp.mjs");
        fs::write(
            &script,
            r#"
import readline from "node:readline";
const rl = readline.createInterface({ input: process.stdin });
const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");
let activeTimer = null;
let activeId = null;
let activeSid = "sess-mock-1";
let currentModel = "opencode/mock-free-1";

rl.on("line", (line) => {
  if (!line.trim()) return;
  const msg = JSON.parse(line);
  if (msg.method === "initialize") {
    send({
      jsonrpc: "2.0",
      id: msg.id,
      result: {
        protocolVersion: 1,
        agentInfo: { name: "mock-opencode", version: "0.9.0" },
        agentCapabilities: { loadSession: true, promptCapabilities: { image: false } },
        authMethods: [{ id: "opencode-login", name: "OpenCode Login", description: "Official CLI login" }],
      },
    });
    return;
  }
  if (msg.method === "authenticate") {
    send({ jsonrpc: "2.0", id: msg.id, result: {} });
    return;
  }
  if (msg.method === "session/new" || msg.method === "session/load") {
    if (msg.params?.sessionId) activeSid = msg.params.sessionId;
    send({
      jsonrpc: "2.0",
      id: msg.id,
      result: {
        sessionId: activeSid,
        configOptions: [{
          id: "model",
          category: "model",
          currentValue: currentModel,
          options: [
            { value: "opencode/mock-free-1", name: "Mock Free 1" },
            { value: "opencode/mock-pro-2", name: "Mock Pro 2" },
          ],
        }],
      },
    });
    return;
  }
  if (msg.method === "session/set_config_option") {
    currentModel = msg.params.value;
    send({ jsonrpc: "2.0", id: msg.id, result: {} });
    return;
  }
  if (msg.method === "session/cancel") {
    if (activeTimer) {
      clearTimeout(activeTimer);
      activeTimer = null;
      if (activeId !== null) {
        send({ jsonrpc: "2.0", id: activeId, result: { stopReason: "cancelled" } });
        activeId = null;
      }
    }
    return;
  }
  if (msg.method === "session/prompt") {
    const text = msg.params.prompt?.[0]?.text ?? "";
    activeId = msg.id;
    if (text.includes("CRASH_NOW")) {
      process.exit(42);
    }
    if (text.includes("NEED_PERM")) {
      send({
        jsonrpc: "2.0",
        id: "perm-1",
        method: "session/request_permission",
        params: {
          sessionId: activeSid,
          toolCall: { title: "Edit README.md", kind: "edit", rawInput: { path: "README.md" } },
          options: [
            { optionId: "allow_once", name: "Allow once", kind: "allow_once" },
            { optionId: "reject_once", name: "Reject", kind: "reject_once" },
          ],
        },
      });
      return;
    }
    if (text.includes("SLOW_TURN")) {
      send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: activeSid, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "Starting..." } } } });
      activeTimer = setTimeout(() => {
        activeTimer = null;
        activeId = null;
        send({ jsonrpc: "2.0", id: msg.id, result: { stopReason: "end_turn" } });
      }, 4000);
      return;
    }
    send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: activeSid, update: { sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "Planning edit" } } } });
    send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: activeSid, update: { sessionUpdate: "tool_call", toolCallId: "t1", title: "Read file", kind: "read", status: "completed" } } });
    send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: activeSid, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: `Model=${currentModel}; ` } } } });
    send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: activeSid, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "Done." } } } });
    activeId = null;
    send({ jsonrpc: "2.0", id: msg.id, result: { stopReason: "end_turn" } });
    return;
  }
  if (msg.id === "perm-1") {
    const outcome = msg.result?.outcome?.optionId ?? msg.result?.outcome?.outcome ?? "cancelled";
    send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: activeSid, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: `PERM:${outcome}` } } } });
    if (activeId !== null) {
      const pid = activeId;
      activeId = null;
      send({ jsonrpc: "2.0", id: pid, result: { stopReason: "end_turn" } });
    }
  }
});
"#,
        )
        .unwrap();
        script
    }

    #[test]
    fn parses_modern_config_options_and_legacy_models() {
        let modern = json!({
            "configOptions": [{
                "id": "model",
                "category": "model",
                "currentValue": "m1",
                "options": [{ "value": "m1", "name": "Model 1" }, { "value": "m2", "name": "Model 2" }]
            }]
        });
        let (opt_id, list, cur) = parse_models_from_session(&modern);
        assert_eq!(opt_id.as_deref(), Some("model"));
        assert_eq!(list.len(), 2);
        assert_eq!(cur.as_deref(), Some("m1"));

        let legacy = json!({
            "models": {
                "currentModelId": "leg-1",
                "availableModels": [{ "modelId": "leg-1", "name": "Legacy 1" }]
            }
        });
        let (_, list2, cur2) = parse_models_from_session(&legacy);
        assert_eq!(list2.len(), 1);
        assert_eq!(cur2.as_deref(), Some("leg-1"));
    }

    #[tokio::test]
    async fn full_acp_stdio_lifecycle_streaming_permission_cancel_and_crash() {
        let dir = std::env::temp_dir().join(format!("alpha-opencode-acp-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let script = write_mock_acp_script(&dir);
        let mgr = Arc::new(OpenCodeAcpManager::new(dir.clone()));

        // 1. Connect & initialize handshake
        let snap = mgr
            .connect_with_program(
                Path::new("node"),
                &[script.display().to_string()],
                &dir,
                None,
                None,
            )
            .await
            .unwrap();
        assert_eq!(snap.connection_state, OpenCodeConnectionState::Connected);
        assert_eq!(snap.auth_methods.len(), 1);
        assert!(snap.capabilities.load_session);

        // 2. Official authenticate
        let auth_snap = mgr.authenticate("opencode-login", None).await.unwrap();
        assert_eq!(auth_snap.auth_status, "authenticated");

        // 3. Session creation + model discovery + selection
        let sess_snap = mgr.ensure_session(&dir, Some("conv-alpha-1"), false, None).await.unwrap();
        assert_eq!(sess_snap.active_session_id.as_deref(), Some("sess-mock-1"));
        assert_eq!(sess_snap.available_models.len(), 2);
        mgr.select_model("opencode/mock-pro-2", None).await.unwrap();

        // 4. Streaming prompt + tool activity
        let out = mgr
            .run_prompt("hello", &dir, Some("conv-alpha-1"), None, Duration::from_secs(10), None)
            .await
            .unwrap();
        assert_eq!(out.output_text, "Model=opencode/mock-pro-2; Done.");
        assert!(!out.cancelled);
        assert_eq!(mgr.status(false).await.recent_tools.len(), 1);

        // 5. Reverse permission request (`session/request_permission`) — requires explicit approval!
        let mgr_p = Arc::clone(&mgr);
        let dir_p = dir.clone();
        let task = tokio::spawn(async move {
            mgr_p
                .run_prompt("NEED_PERM", &dir_p, Some("conv-alpha-1"), None, Duration::from_secs(10), None)
                .await
        });
        let mut req_id = None;
        for _ in 0..40 {
            let st = mgr.status(false).await;
            if let Some(p) = st.pending_permissions.first() {
                req_id = Some(p.request_id.clone());
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let rid = req_id.expect("permission request should be surfaced");
        mgr.respond_permission(&rid, Some("allow_once".to_string())).await.unwrap();
        let perm_out = task.await.unwrap().unwrap();
        assert_eq!(perm_out.output_text, "PERM:allow_once");

        // 6. Cancellation mid-turn
        let mgr_c = Arc::clone(&mgr);
        let dir_c = dir.clone();
        let slow = tokio::spawn(async move {
            mgr_c
                .run_prompt("SLOW_TURN", &dir_c, Some("conv-alpha-1"), None, Duration::from_secs(10), None)
                .await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        mgr.cancel_active_task(None).await.unwrap();
        let cancel_out = slow.await.unwrap().unwrap();
        assert!(cancel_out.cancelled);

        // 7. Crash recovery & persistence across restart
        let crash_res = mgr
            .run_prompt("CRASH_NOW", &dir, Some("conv-alpha-1"), None, Duration::from_secs(10), None)
            .await;
        assert!(crash_res.is_err());
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(mgr.status(false).await.connection_state, OpenCodeConnectionState::Disconnected);

        let reloaded = OpenCodeAcpManager::new(dir.clone());
        assert_eq!(reloaded.status(false).await.selected_model.as_deref(), Some("opencode/mock-pro-2"));
        assert_eq!(
            load_prefs(&dir).session_map.get("conv-alpha-1").map(String::as_str),
            Some("sess-mock-1")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn live_opencode_acp_binary_round_trip_isolated_xdg() {
        let Some(bin) = find_opencode_binary() else {
            return; // Honest skip when opencode is absent.
        };
        let dir = std::env::temp_dir().join(format!("alpha-opencode-live-{}", uuid::Uuid::new_v4().simple()));
        let xdg = dir.join("xdg");
        fs::create_dir_all(xdg.join("data")).unwrap();
        fs::create_dir_all(xdg.join("config")).unwrap();
        fs::create_dir_all(xdg.join("cache")).unwrap();
        fs::create_dir_all(xdg.join("state")).unwrap();

        // Scope XDG_* strictly so this test never touches user's existing opencode.db.
        let prev_data = std::env::var_os("XDG_DATA_HOME");
        let prev_cfg = std::env::var_os("XDG_CONFIG_HOME");
        let prev_cache = std::env::var_os("XDG_CACHE_HOME");
        let prev_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_DATA_HOME", xdg.join("data"));
        std::env::set_var("XDG_CONFIG_HOME", xdg.join("config"));
        std::env::set_var("XDG_CACHE_HOME", xdg.join("cache"));
        std::env::set_var("XDG_STATE_HOME", xdg.join("state"));

        let mgr = OpenCodeAcpManager::new(dir.clone());
        let args = vec!["acp".to_string(), "--cwd".to_string(), dir.display().to_string()];
        let snap = mgr.connect_with_program(&bin, &args, &dir, None, None).await;

        // Restore env immediately after subprocess inherited scoped values.
        match prev_data { Some(v) => std::env::set_var("XDG_DATA_HOME", v), None => std::env::remove_var("XDG_DATA_HOME") }
        match prev_cfg { Some(v) => std::env::set_var("XDG_CONFIG_HOME", v), None => std::env::remove_var("XDG_CONFIG_HOME") }
        match prev_cache { Some(v) => std::env::set_var("XDG_CACHE_HOME", v), None => std::env::remove_var("XDG_CACHE_HOME") }
        match prev_state { Some(v) => std::env::set_var("XDG_STATE_HOME", v), None => std::env::remove_var("XDG_STATE_HOME") }

        let snap = snap.expect("real opencode acp initialize should succeed");
        assert_eq!(snap.capabilities.protocol_version, Some(1));
        assert_eq!(snap.capabilities.agent_name.as_deref(), Some("OpenCode"));
        assert!(!snap.auth_methods.is_empty());

        let sess = mgr.ensure_session(&dir, Some("conv-live-1"), false, None).await.expect("session/new should succeed");
        assert!(sess.active_session_id.is_some());
        assert!(!sess.available_models.is_empty(), "real opencode 1.19.6 should advertise models via configOptions");

        let out = mgr
            .run_prompt("Reply with the exact word PONG only.", &dir, Some("conv-live-1"), None, Duration::from_secs(45), None)
            .await
            .expect("live prompt turn should succeed");
        assert!(out.output_text.to_ascii_uppercase().contains("PONG"), "unexpected reply: {}", out.output_text);

        mgr.disconnect(None).await;
        let _ = fs::remove_dir_all(&dir);
    }
}
