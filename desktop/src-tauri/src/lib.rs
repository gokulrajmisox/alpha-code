#![forbid(unsafe_code)]

mod agent_profiles;
mod alpha_swarm;
mod companion_overlay;
mod computer_use_agent;
mod daemon_client;
mod daemon_session;
mod desktop_tools;
mod execution_harness;
mod execution_tools;
mod execution_types;
mod conversation_workspace;
mod git_workspace;
mod github_integration;
mod jarvis_session;
mod logger;
mod mcp_config;
mod memory_commands;
mod models;
mod ollama_runtime;
mod opencode_acp;
mod orchestration_config;
mod parity_commands;
mod permissions;
mod product_commands;
mod provider_adapter;
mod provider_registry;
mod secret_store;
mod slash_commands;
mod swarm_traffic;
mod tui_parity;
mod vision_bridge;
mod vision_cli_runner;
mod vision_orchestrator;
mod voice_engine;
mod voice_intent;

use agent_profiles::{
    load_agent_profiles, remove_agent_profile_from, save_agent_profile_to, AgentRoleProfile,
};
use alpha_memory::AlphaMemoryEngine;
use chrono::Utc;
use daemon_client::{DaemonClientManager, DaemonConnectionStatus, DaemonError};
use daemon_session::DaemonSessionManager;
use execution_harness::{ExecutionManager, HarnessRunConfig};
use execution_types::{
    ExecutionDetail, ExecutionRecord, ExecutionRole, StartExecutionInput,
};
use logger::{log_event, redact_secrets};
use mcp_config::{
    add_mcp_server_to, read_mcp_summaries_from, remove_mcp_server_from, strip_utf8_bom,
    write_json_atomic,
};
use models::*;
use provider_registry::{
    build_provider_registry, discover_provider_models as discover_provider_http,
    probe_provider_endpoint as probe_provider_http, remove_custom_provider_from,
    save_custom_provider_to, CustomProviderConfig, ModelDiscoveryResult, ProviderProbeResult,
    ProviderRegistryEntry,
};
use secret_store::{
    delete_secret_from_keyring, env_var_for_provider, is_safe_env_var_name,
    resolve_provider_env_for_spawn, resolve_provider_env_with_extra, save_secret_to_keyring,
    validate_api_key,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use swarm_traffic::{append_desktop_comm_log, load_traffic_feed, SwarmTrafficFeed};
use sysinfo::{Pid, System};
use tauri::{Emitter, Manager};
use uuid::Uuid;

const MAX_ATTACHMENT_BYTES: u64 = 25 * 1024 * 1024;
const BLOCKED_ATTACHMENT_EXTS: [&str; 7] = ["exe", "dll", "so", "dylib", "msi", "dmg", "iso"];

struct AppState {
    vision_sidecar: Mutex<Option<Child>>,
    running_tasks: Arc<Mutex<HashMap<String, Child>>>,
    daemon: Arc<DaemonClientManager>,
    daemon_session: Arc<DaemonSessionManager>,
    memory_engine: Mutex<Option<Arc<AlphaMemoryEngine>>>,
    memory_cancel: Arc<AtomicBool>,
    execution_manager: Mutex<Option<Arc<ExecutionManager>>>,
    vision: vision_bridge::EmbeddedVisionState,
    voice: Mutex<Option<Arc<voice_engine::VoiceManager>>>,
    jarvis: Mutex<Option<Arc<jarvis_session::JarvisManager>>>,
    opencode: Mutex<Option<Arc<opencode_acp::OpenCodeAcpManager>>>,
    ollama: Mutex<Option<Arc<ollama_runtime::OllamaManager>>>,
    computer_use: Mutex<Option<Arc<computer_use_agent::ComputerUseManager>>>,
    permissions: Arc<permissions::PermissionStore>,
    swarm_orchestrator: Arc<alpha_swarm::AlphaSwarmOrchestrator>,
    terminal_sessions: Arc<desktop_tools::TerminalSessionRegistry>,
    vision_orchestrator: Arc<vision_orchestrator::VisionOrchestrator>,
}

impl Default for AppState {
    fn default() -> Self {
        let home = alpha_home();
        let perms = permissions::PermissionStore::new(home.clone());
        let swarm = alpha_swarm::AlphaSwarmOrchestrator::new(home.clone(), Arc::clone(&perms));
        let vision_orch = Arc::new(vision_orchestrator::VisionOrchestrator::with_home(home.clone()));
        if let Some(prof) = jarvis_session::load_prefs(&home).resource_profile {
            vision_orch.capture_pipeline.set_resource_profile(
                alpha_vision::adaptive_capture::ResourceProfile::from_str_lossy(&prof),
            );
        }
        Self {
            vision_sidecar: Mutex::new(None),
            running_tasks: Arc::new(Mutex::new(HashMap::new())),
            daemon: Arc::new(DaemonClientManager::default()),
            daemon_session: Arc::new(DaemonSessionManager::default()),
            memory_engine: Mutex::new(None),
            memory_cancel: Arc::new(AtomicBool::new(false)),
            execution_manager: Mutex::new(None),
            vision: vision_bridge::EmbeddedVisionState::default(),
            voice: Mutex::new(None),
            jarvis: Mutex::new(None),
            opencode: Mutex::new(None),
            ollama: Mutex::new(None),
            computer_use: Mutex::new(None),
            permissions: perms,
            swarm_orchestrator: swarm,
            terminal_sessions: Arc::new(desktop_tools::TerminalSessionRegistry::default()),
            vision_orchestrator: vision_orch,
        }
    }
}

fn alpha_home() -> PathBuf {
    if let Ok(custom) = std::env::var("ALPHA_HOME") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".alpha")
}

fn projects_path() -> PathBuf {
    alpha_home().join("desktop-projects.json")
}

fn settings_path() -> PathBuf {
    alpha_home().join("desktop-settings.json")
}

fn activity_path() -> PathBuf {
    alpha_home().join("desktop-activity.json")
}

fn legacy_secrets_path() -> PathBuf {
    alpha_home().join("desktop-secrets.env")
}

fn mcp_config_path() -> PathBuf {
    alpha_home().join("mcp.json")
}

fn comm_log_path() -> PathBuf {
    alpha_home().join("desktop-comm-log.json")
}

fn custom_providers_path() -> PathBuf {
    alpha_home().join("desktop-providers.json")
}

fn agent_profiles_path() -> PathBuf {
    alpha_home().join("desktop-agent-profiles.json")
}

fn task_logs_dir() -> PathBuf {
    alpha_home().join("logs").join("desktop-tasks")
}

fn find_alpha_binary() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "alpha.exe" } else { "alpha" };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let home = dirs::home_dir()?;
    let candidates = [
        home.join(".local/bin").join(exe_name),
        home.join(".alpha/builds/current").join(exe_name),
        home.join(".alpha/builds/stable").join(exe_name),
        PathBuf::from(r"D:\alpha-code-main\target\release").join(exe_name),
        PathBuf::from(r"D:\alpha-code-main\target\debug").join(exe_name),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn read_json_vec<T: for<'de> serde::Deserialize<'de>>(path: &Path) -> Vec<T> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(strip_utf8_bom(&s)).ok())
        .unwrap_or_default()
}

fn append_activity(
    event_type: &str,
    title: impl Into<String>,
    detail: impl Into<String>,
    project_name: Option<String>,
    agent_label: Option<String>,
    severity: &str,
) {
    let mut items: Vec<ActivityEvent> = read_json_vec(&activity_path());
    items.insert(
        0,
        ActivityEvent {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            event_type: event_type.to_string(),
            title: title.into(),
            detail: redact_secrets(&detail.into()),
            project_name,
            agent_label,
            severity: severity.to_string(),
        },
    );
    items.truncate(300);
    let _ = write_json_atomic(&activity_path(), &items);
}

fn load_stored_settings() -> StoredDesktopSettings {
    fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(strip_utf8_bom(&s)).ok())
        .unwrap_or_default()
}

fn registry_with_prefs() -> Vec<ProviderRegistryEntry> {
    let s = load_stored_settings();
    provider_registry::build_provider_registry_with_prefs(
        &alpha_home(),
        &legacy_secrets_path(),
        &s.provider_selected_models,
        &s.manual_models,
    )
}

fn provider_statuses() -> Vec<ProviderStatus> {
    registry_with_prefs()
        .into_iter()
        .map(|entry| ProviderStatus {
            id: entry.id,
            name: entry.name,
            description: entry.description,
            env_var: entry.env_var,
            configured: entry.configured,
            local: entry.local,
            default_model: entry.default_model,
            selected_model: entry.selected_model,
            manual_models: entry.manual_models,
            shadowed_builtin: entry.shadowed_builtin,
        })
        .collect()
}

fn is_sensitive_path(rel: &str) -> bool {
    let lower = rel.replace('\\', "/").to_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name == "protected-canary.txt"
        || file_name == "desktop-secrets.env"
        || file_name == "id_rsa"
        || file_name == "id_ed25519"
        || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".pfx")
        || file_name.ends_with(".kdbx")
        || file_name.contains("auth.json")
        || lower.contains("credentials/")
        || lower.starts_with(".aws/")
        || lower.contains("/.aws/")
        || lower.starts_with(".git/")
        || lower.contains("/.git/")
}

fn run_git(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir).args(args).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn detect_tech_stack(dir: &Path) -> Vec<String> {
    let mut stack = Vec::new();
    if dir.join("Cargo.toml").is_file() {
        stack.push("Rust".to_string());
    }
    if dir.join("package.json").is_file() {
        stack.push("TypeScript / JS".to_string());
    }
    if dir.join("pyproject.toml").is_file() || dir.join("requirements.txt").is_file() {
        stack.push("Python".to_string());
    }
    if dir.join("go.mod").is_file() {
        stack.push("Go".to_string());
    }
    if dir.join("flake.nix").is_file() {
        stack.push("Nix".to_string());
    }
    if dir.join("src-tauri").is_dir() || dir.join("desktop/src-tauri").is_dir() {
        stack.push("Tauri".to_string());
    }
    stack
}

fn refresh_project_git_meta(p: &mut ProjectRecord) {
    let dir = PathBuf::from(&p.path);
    if !dir.is_dir() {
        p.branch = None;
        return;
    }
    p.branch = run_git(&dir, &["branch", "--show-current"]).filter(|s| !s.is_empty());
    p.repository = run_git(&dir, &["remote", "get-url", "origin"]).filter(|s| !s.is_empty());
    let detected = detect_tech_stack(&dir);
    if !detected.is_empty() {
        p.tech_stack = detected;
    }
}

fn load_projects() -> Vec<ProjectRecord> {
    read_json_vec(&projects_path())
}

fn save_projects(list: &[ProjectRecord]) -> Result<(), String> {
    write_json_atomic(&projects_path(), &list)
}

/// Count only PID marker files whose stored numeric PID matches a currently alive OS process.
fn count_alive_pid_files(dir: &Path, sys: &System) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut alive = 0usize;
    for entry in rd.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(pid) = raw.trim().parse::<u32>() else {
            continue;
        };
        if pid > 0 && sys.process(Pid::from_u32(pid)).is_some() {
            alive += 1;
        }
    }
    alive
}

fn compute_runtime_connection(
    has_binary: bool,
    alive_daemons: usize,
    vision_reachable: bool,
) -> &'static str {
    if alive_daemons > 0 {
        "connected"
    } else if has_binary || vision_reachable {
        "degraded"
    } else {
        "offline"
    }
}

fn load_servers(sys: &System) -> Vec<DaemonServerInfo> {
    let path = alpha_home().join("servers.json");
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
    map.values()
        .map(|entry| {
            let pid = entry.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
            let alive = pid > 0 && sys.process(Pid::from_u32(pid)).is_some();
            DaemonServerInfo {
                id: entry.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                name: entry.get("name").and_then(Value::as_str).unwrap_or("daemon").to_string(),
                version: entry.get("version").and_then(Value::as_str).unwrap_or("unknown").to_string(),
                pid,
                started_at: entry.get("started_at").and_then(Value::as_str).unwrap_or("").to_string(),
                session_count: entry
                    .get("sessions")
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0),
                alive,
            }
        })
        .collect()
}

fn build_http_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string())
}

fn map_vision_offline(bind_addr: &str, err: String, managed: bool) -> VisionStatus {
    VisionStatus {
        reachable: false,
        sidecar_managed: managed,
        bind_addr: bind_addr.to_string(),
        state: "DISCONNECTED".to_string(),
        os: std::env::consts::OS.to_string(),
        display_server: "unavailable".to_string(),
        screen_capture_supported: cfg!(target_os = "windows"),
        mouse_control_supported: cfg!(target_os = "windows"),
        keyboard_control_supported: cfg!(target_os = "windows"),
        unsupported_reasons: if cfg!(target_os = "windows") {
            Vec::new()
        } else {
            vec!["Live non-Windows alpha-vision backends are not yet implemented; use --mock for testing.".to_string()]
        },
        provider: "ollama".to_string(),
        model: "not connected".to_string(),
        local_only: true,
        mic_streaming: false,
        voice_mode: "text_only".to_string(),
        hud_exclusion_active: false,
        active_agent: None,
        active_action: None,
        active_window: None,
        connected_display: None,
        preview_data_url: None,
        pending_approval: None,
        windows: Vec::new(),
        audit_log: Vec::new(),
        error: Some(err),
    }
}

fn parse_vision_windows_json(val: &Value) -> Vec<VisionWindowInfo> {
    val.get("windows")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|w| {
                    let focused = w
                        .get("is_foreground")
                        .or_else(|| w.get("focused"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let app = w
                        .get("app_name")
                        .or_else(|| w.get("process"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            w.get("pid")
                                .and_then(Value::as_u64)
                                .map(|pid| format!("pid:{pid}"))
                                .unwrap_or_default()
                        });
                    VisionWindowInfo {
                        id: w.get("id").map(|v| v.to_string()).unwrap_or_default(),
                        title: w.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                        app,
                        width: w.pointer("/rect/width").and_then(Value::as_i64).unwrap_or(0) as i32,
                        height: w.pointer("/rect/height").and_then(Value::as_i64).unwrap_or(0) as i32,
                        focused,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_vision_status_json(
    bind_addr: &str,
    json: &Value,
    windows: Vec<VisionWindowInfo>,
    managed: bool,
) -> VisionStatus {
    let status = json.get("status").unwrap_or(&Value::Null);
    let caps = status.get("capabilities").unwrap_or(&Value::Null);
    let safety = status.get("safety").unwrap_or(&Value::Null);
    let provider = status.get("provider").unwrap_or(&Value::Null);
    let voice = status.get("voice").unwrap_or(&Value::Null);

    // Canonical alpha-vision field is `safety.audit_tail` (keep `audit_log` fallback).
    let audit_log: Vec<VisionAuditEntry> = safety
        .get("audit_tail")
        .or_else(|| safety.get("audit_log"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .rev()
                .take(40)
                .map(|e| VisionAuditEntry {
                    timestamp_ms: e.get("timestamp_ms").and_then(Value::as_u64).unwrap_or(0),
                    actor: e.get("actor").and_then(Value::as_str).unwrap_or("").to_string(),
                    event: e
                        .get("event")
                        .or_else(|| e.get("action"))
                        .and_then(Value::as_str)
                        .unwrap_or("event")
                        .to_string(),
                    detail: e
                        .get("detail")
                        .or_else(|| e.get("reason"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let pending_approval = safety.get("pending_confirmation").and_then(|pc| {
        if pc.is_null() {
            return None;
        }
        let summary = pc
            .get("summary")
            .or_else(|| pc.get("action_summary"))
            .and_then(Value::as_str)
            .unwrap_or("Sensitive desktop action")
            .to_string();
        let reason = pc
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("Explicit approval required")
            .to_string();
        let risk_level = pc
            .get("risk_level")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if reason.to_lowercase().contains("destructive")
                    || summary.to_lowercase().contains("destructive")
                {
                    "high".to_string()
                } else {
                    "medium".to_string()
                }
            });
        Some(VisionApprovalPrompt {
            ticket_id: pc.get("ticket_id").and_then(Value::as_u64).unwrap_or(0),
            action_summary: summary,
            reason,
            risk_level,
        })
    });

    let active_window = windows
        .iter()
        .find(|w| w.focused)
        .map(|w| w.title.clone())
        .or_else(|| {
            status
                .pointer("/active_window/title")
                .and_then(Value::as_str)
                .map(str::to_string)
        });

    let active_agent = safety
        .pointer("/active_lease/owner_agent_id")
        .or_else(|| safety.get("active_owner"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let active_action = safety
        .get("last_stop_reason")
        .or_else(|| safety.get("last_reason"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let unsupported_reasons = caps
        .get("unsupported_reasons")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    VisionStatus {
        reachable: true,
        sidecar_managed: managed,
        bind_addr: bind_addr.to_string(),
        state: safety
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("IDLE")
            .to_string(),
        os: caps
            .get("os")
            .and_then(Value::as_str)
            .unwrap_or(std::env::consts::OS)
            .to_string(),
        display_server: caps
            .get("display_server")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string(),
        screen_capture_supported: caps
            .get("screen_capture")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        mouse_control_supported: caps
            .get("mouse_control")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        keyboard_control_supported: caps
            .get("keyboard_control")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        unsupported_reasons,
        provider: provider
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("ollama")
            .to_string(),
        model: provider
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        local_only: provider
            .get("local_only")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        mic_streaming: voice
            .get("mic_streaming")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        voice_mode: voice
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("text_only")
            .to_string(),
        hud_exclusion_active: status
            .get("hud_exclusion_active")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        active_agent,
        active_action,
        active_window,
        connected_display: status
            .pointer("/last_frame/width")
            .zip(status.pointer("/last_frame/height"))
            .map(|(w, h)| format!("{w}x{h} primary")),
        preview_data_url: json
            .get("preview_data_url")
            .and_then(Value::as_str)
            .map(str::to_string),
        pending_approval,
        windows,
        audit_log,
        error: None,
    }
}

async fn fetch_vision_windows(client: &reqwest::Client, bind_addr: &str) -> Vec<VisionWindowInfo> {
    let Ok(resp) = client.get(format!("http://{bind_addr}/api/windows")).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    parse_vision_windows_json(&val)
}

async fn fetch_vision_status_internal(
    bind_addr: &str,
    managed: bool,
    timeout: Duration,
) -> VisionStatus {
    let client = match build_http_client(timeout) {
        Ok(c) => c,
        Err(e) => return map_vision_offline(bind_addr, e, managed),
    };
    let status_url = format!("http://{bind_addr}/api/status");
    let resp = match client.get(&status_url).send().await {
        Ok(r) => r,
        Err(e) => {
            return map_vision_offline(
                bind_addr,
                format!("ALPHA VISION server not reachable at {bind_addr}: {e}"),
                managed,
            );
        }
    };
    if !resp.status().is_success() {
        let code = resp.status();
        return map_vision_offline(
            bind_addr,
            format!("ALPHA VISION returned HTTP {code} from /api/status"),
            managed,
        );
    }
    let json: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return map_vision_offline(bind_addr, format!("invalid status reply: {e}"), managed),
    };
    let windows = fetch_vision_windows(&client, bind_addr).await;
    parse_vision_status_json(bind_addr, &json, windows, managed)
}

async fn sync_vision_local_only(bind_addr: &str, local_only: bool) -> Result<(), String> {
    let client = build_http_client(Duration::from_secs(2))?;
    let resp = client
        .get(format!("http://{bind_addr}/api/status"))
        .send()
        .await
        .map_err(|e| format!("Vision unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Vision status returned HTTP {}", resp.status()));
    }
    let status: Value = resp.json().await.map_err(|e| e.to_string())?;
    let provider = status
        .pointer("/status/provider/provider")
        .and_then(Value::as_str)
        .unwrap_or("ollama");
    let model = status
        .pointer("/status/provider/model")
        .and_then(Value::as_str)
        .unwrap_or("qwen2.5-vl");
    let post = client
        .post(format!("http://{bind_addr}/api/provider"))
        .json(&json!({
            "provider": provider,
            "model": model,
            "local_only": local_only,
        }))
        .send()
        .await
        .map_err(|e| format!("Could not sync vision local_only: {e}"))?;
    if !post.status().is_success() {
        let code = post.status();
        let body = post.text().await.unwrap_or_default();
        return Err(format!("Vision rejected provider sync (HTTP {code}): {body}"));
    }
    Ok(())
}

async fn extract_http_error(prefix: &str, resp: reqwest::Response) -> String {
    let status = resp.status();
    let txt = resp.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&txt)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| txt.trim().to_string());
    if detail.is_empty() {
        format!("{prefix} (HTTP {status})")
    } else {
        format!("{prefix} (HTTP {status}): {detail}")
    }
}

async fn post_vision_confirm(
    bind_addr: &str,
    ticket_id: u64,
    approve: bool,
) -> Result<(), String> {
    let client = build_http_client(Duration::from_secs(3))?;
    let endpoint = if approve { "/api/confirm" } else { "/api/deny" };
    let body = if approve {
        json!({ "ticket_id": ticket_id })
    } else {
        json!({})
    };
    let resp = client
        .post(format!("http://{bind_addr}{endpoint}"))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Vision approval request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision approval rejected", resp).await);
    }
    Ok(())
}

async fn post_vision_mic(bind_addr: &str, active: bool) -> Result<(), String> {
    let client = build_http_client(Duration::from_secs(3))?;
    let resp = client
        .post(format!("http://{bind_addr}/api/voice"))
        .json(&json!({ "mic_streaming": active }))
        .send()
        .await
        .map_err(|e| format!("Vision mic update failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision mic update rejected", resp).await);
    }
    Ok(())
}

fn sidecar_alive(state: &tauri::State<'_, AppState>) -> bool {
    let mut guard = state.vision_sidecar.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(None) => return true,
            _ => {
                *guard = None;
            }
        }
    }
    false
}

fn cleanup_children(state: &AppState) {
    state.vision_orchestrator.stop_continuous_perception();
    state.vision_orchestrator.stop_terminals();
    state.terminal_sessions.stop_all();
    if let Ok(mut guard) = state.vision_sidecar.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    if let Ok(mut tasks) = state.running_tasks.lock() {
        for (_, mut child) in tasks.drain() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[tauri::command]
async fn get_runtime_overview(state: tauri::State<'_, AppState>) -> Result<RuntimeOverview, String> {
    let home = alpha_home();
    let settings = load_stored_settings();

    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let servers = load_servers(&sys);
    let active_daemon_count = servers.iter().filter(|s| s.alive).count();
    let daemon_alive = active_daemon_count > 0;
    let providers = provider_statuses();
    let configured_providers_count = providers.iter().filter(|p| p.configured && !p.local).count();
    let alpha_bin = find_alpha_binary();
    let active_agent_count = count_alive_pid_files(&home.join("active_pids"), &sys);
    let streaming_session_count = count_alive_pid_files(&home.join("streaming_pids"), &sys);

    let total_gb = (sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0);
    let avail_gb = (sys.available_memory() as f64) / (1024.0 * 1024.0 * 1024.0);

    let managed = sidecar_alive(&state);
    // Short probe timeout so local runtime status stays responsive when Vision isn't running.
    let vision = fetch_vision_status_internal(
        &settings.vision_bind_addr,
        managed,
        Duration::from_millis(800),
    )
    .await;

    let mut notes = Vec::new();
    if alpha_bin.is_none() {
        notes.push("`alpha` binary not detected on PATH; build it from source to dispatch headless prompts or start ALPHA VISION.".to_string());
    }
    if !daemon_alive {
        notes.push("No live `alpha serve` daemon detected in servers.json.".to_string());
    }
    let projects = load_projects();
    let connection =
        compute_runtime_connection(alpha_bin.is_some(), active_daemon_count, vision.reachable);

    Ok(RuntimeOverview {
        connection: connection.to_string(),
        alpha_home_exists: home.is_dir(),
        alpha_home_path: home.display().to_string(),
        alpha_binary_path: alpha_bin.map(|p| p.display().to_string()),
        daemon_alive,
        active_daemon_count,
        active_servers: servers,
        configured_providers_count,
        active_agent_count,
        streaming_session_count,
        platform_os: std::env::consts::OS.to_string(),
        platform_arch: std::env::consts::ARCH.to_string(),
        total_memory_gb: if total_gb > 0.0 { Some(total_gb) } else { None },
        available_memory_gb: if avail_gb > 0.0 { Some(avail_gb) } else { None },
        vision_reachable: vision.reachable,
        vision_bind: settings.vision_bind_addr,
        onboarding_needed: projects.is_empty(),
        notes,
    })
}

#[tauri::command]
fn list_projects(include_archived: Option<bool>) -> Result<Vec<ProjectRecord>, String> {
    let mut list = load_projects();
    for p in &mut list {
        refresh_project_git_meta(p);
    }
    if !include_archived.unwrap_or(true) {
        list.retain(|p| !p.archived);
    }
    Ok(list)
}

#[tauri::command]
fn create_project(input: CreateProjectInput) -> Result<ProjectRecord, String> {
    let dir = PathBuf::from(input.path.trim());
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create folder: {e}"))?;
    if input.initialize_git.unwrap_or(true) && !dir.join(".git").exists() {
        let mut cmd = Command::new("git");
        cmd.current_dir(&dir).args(["init", "-b", "main"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let _ = cmd.output();
    }
    let mut record = ProjectRecord {
        id: Uuid::new_v4().to_string(),
        name: input.name.trim().to_string(),
        path: dir
            .canonicalize()
            .unwrap_or(dir)
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_string(),
        repository: None,
        branch: None,
        last_activity: Utc::now().to_rfc3339(),
        status: "idle".to_string(),
        tasks_completed: 0,
        tasks_total: 0,
        tech_stack: Vec::new(),
        pinned: false,
        archived: false,
        description: input.description.filter(|s| !s.trim().is_empty()),
    };
    refresh_project_git_meta(&mut record);

    let mut list = load_projects();
    list.push(record.clone());
    save_projects(&list)?;
    append_activity(
        "system",
        format!("Created project {}", record.name),
        record.path.clone(),
        Some(record.name.clone()),
        None,
        "success",
    );
    Ok(record)
}

#[tauri::command]
fn import_project(path: String, name: Option<String>) -> Result<ProjectRecord, String> {
    let raw = PathBuf::from(path.trim());
    if !raw.is_dir() {
        return Err(format!("Folder does not exist: {}", raw.display()));
    }
    let canon = raw.canonicalize().unwrap_or(raw);
    let clean_path = canon
        .display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .to_string();
    let derived_name = name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            canon
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Project".to_string())
        });

    let mut list = load_projects();
    if let Some(existing) = list
        .iter_mut()
        .find(|p| p.path.eq_ignore_ascii_case(&clean_path))
    {
        existing.archived = false;
        existing.last_activity = Utc::now().to_rfc3339();
        refresh_project_git_meta(existing);
        let cloned = existing.clone();
        save_projects(&list)?;
        return Ok(cloned);
    }

    let mut record = ProjectRecord {
        id: Uuid::new_v4().to_string(),
        name: derived_name,
        path: clean_path,
        repository: None,
        branch: None,
        last_activity: Utc::now().to_rfc3339(),
        status: "idle".to_string(),
        tasks_completed: 0,
        tasks_total: 0,
        tech_stack: Vec::new(),
        pinned: false,
        archived: false,
        description: None,
    };
    refresh_project_git_meta(&mut record);
    list.push(record.clone());
    save_projects(&list)?;
    append_activity(
        "system",
        format!("Imported repository {}", record.name),
        record.path.clone(),
        Some(record.name.clone()),
        None,
        "info",
    );
    Ok(record)
}

#[tauri::command]
fn update_project_flags(
    project_id: String,
    pinned: Option<bool>,
    archived: Option<bool>,
    status: Option<String>,
) -> Result<ProjectRecord, String> {
    let mut list = load_projects();
    let Some(p) = list.iter_mut().find(|x| x.id == project_id) else {
        return Err("Project not found".to_string());
    };
    if let Some(v) = pinned {
        p.pinned = v;
    }
    if let Some(v) = archived {
        p.archived = v;
        if v {
            p.status = "archived".to_string();
        } else if p.status == "archived" {
            p.status = "idle".to_string();
        }
    }
    if let Some(s) = status {
        p.status = s;
    }
    let updated = p.clone();
    save_projects(&list)?;
    Ok(updated)
}

#[tauri::command]
fn remove_project(project_id: String) -> Result<(), String> {
    let mut list = load_projects();
    list.retain(|x| x.id != project_id);
    save_projects(&list)
}

fn find_project(project_id: &str) -> Result<ProjectRecord, String> {
    load_projects()
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or_else(|| "Project not found".to_string())
}

fn read_dir_entries(root: &Path, rel_prefix: &str) -> Vec<FileEntry> {
    let target = if rel_prefix.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel_prefix)
    };
    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&target) {
        for entry in rd.filter_map(Result::ok).take(200) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "node_modules" || name == "target" || name == ".git" {
                continue;
            }
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let rel_path = if rel_prefix.is_empty() {
                name.clone()
            } else {
                format!("{rel_prefix}/{name}")
            };
            entries.push(FileEntry {
                name,
                path: rel_path,
                is_dir,
                size_bytes,
            });
        }
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}

#[tauri::command]
fn get_workspace_snapshot(project_id: String) -> Result<WorkspaceSnapshot, String> {
    let mut project = find_project(&project_id)?;
    refresh_project_git_meta(&mut project);
    let dir = PathBuf::from(&project.path);
    let exists = dir.is_dir();
    if !exists {
        return Ok(WorkspaceSnapshot {
            project,
            exists: false,
            is_git_repo: false,
            branch: None,
            git_files: Vec::new(),
            recent_commits: Vec::new(),
            top_entries: Vec::new(),
            readme_preview: None,
        });
    }

    let is_git_repo = run_git(&dir, &["rev-parse", "--is-inside-work-tree"])
        .map(|s| s == "true")
        .unwrap_or(false);
    let branch = if is_git_repo {
        run_git(&dir, &["branch", "--show-current"]).filter(|s| !s.is_empty())
    } else {
        None
    };

    let mut git_files = Vec::new();
    if is_git_repo {
        if let Some(out) = run_git(&dir, &["status", "--porcelain=v1"]) {
            for line in out.lines().take(200) {
                if line.len() < 4 {
                    continue;
                }
                let x = line.chars().next().unwrap_or(' ');
                let y = line.chars().nth(1).unwrap_or(' ');
                let status = format!("{x}{y}").trim().to_string();
                let fpath = line[3..].trim().to_string();
                git_files.push(GitChangedFile {
                    path: fpath,
                    status: if status.is_empty() {
                        "M".to_string()
                    } else {
                        status
                    },
                    staged: x != ' ' && x != '?',
                });
            }
        }
    }

    let mut recent_commits = Vec::new();
    if is_git_repo {
        if let Some(log) = run_git(&dir, &["log", "-n", "10", "--pretty=format:%h|%s|%cr|%an"]) {
            for line in log.lines() {
                let parts: Vec<&str> = line.splitn(4, '|').collect();
                if parts.len() == 4 {
                    recent_commits.push(GitCommitSummary {
                        hash: parts[0].to_string(),
                        summary: parts[1].to_string(),
                        relative_date: parts[2].to_string(),
                        author: parts[3].to_string(),
                    });
                }
            }
        }
    }

    let top_entries = read_dir_entries(&dir, "");
    let readme_preview = ["README.md", "readme.md", "README.txt"]
        .into_iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| s.chars().take(6000).collect());

    Ok(WorkspaceSnapshot {
        project,
        exists: true,
        is_git_repo,
        branch,
        git_files,
        recent_commits,
        top_entries,
        readme_preview,
    })
}

#[tauri::command]
fn list_workspace_dir(project_id: String, relative_path: String) -> Result<Vec<FileEntry>, String> {
    let project = find_project(&project_id)?;
    let root = PathBuf::from(&project.path)
        .canonicalize()
        .map_err(|e| format!("Workspace unavailable: {e}"))?;
    let trimmed = relative_path.trim().replace('\\', "/");
    let clean = trimmed.trim_matches('/');
    if clean.is_empty() {
        return Ok(read_dir_entries(&root, ""));
    }
    let rel = Path::new(clean);
    if rel.is_absolute() || rel.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Access outside workspace is blocked.".to_string());
    }
    let target = root
        .join(rel)
        .canonicalize()
        .map_err(|e| format!("Folder not found: {e}"))?;
    if !target.starts_with(&root) || !target.is_dir() {
        return Err("Access outside workspace is blocked.".to_string());
    }
    Ok(read_dir_entries(&root, clean))
}

#[tauri::command]
fn read_workspace_file(project_id: String, relative_path: String) -> Result<FileReadResult, String> {
    let project = find_project(&project_id)?;
    let root = PathBuf::from(&project.path)
        .canonicalize()
        .map_err(|e| format!("Workspace unavailable: {e}"))?;

    let rel = Path::new(&relative_path);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
    {
        return Err("Access outside workspace is blocked.".to_string());
    }

    if is_sensitive_path(&relative_path) {
        return Ok(FileReadResult {
            path: relative_path,
            content: "[Redacted: sensitive file contents are never displayed in the desktop UI.]"
                .to_string(),
            truncated: false,
            redacted: true,
        });
    }

    let target = root
        .join(rel)
        .canonicalize()
        .map_err(|e| format!("File not found: {e}"))?;
    if !target.starts_with(&root) {
        return Err("Access outside workspace is blocked.".to_string());
    }
    if is_sensitive_path(&target.to_string_lossy()) {
        return Ok(FileReadResult {
            path: relative_path,
            content: "[Redacted: sensitive file contents are never displayed in the desktop UI.]"
                .to_string(),
            truncated: false,
            redacted: true,
        });
    }

    let bytes = fs::read(&target).map_err(|e| format!("Could not read file: {e}"))?;
    const MAX_BYTES: usize = 128 * 1024;
    let truncated = bytes.len() > MAX_BYTES;
    let slice = if truncated {
        &bytes[..MAX_BYTES]
    } else {
        &bytes[..]
    };
    let content = String::from_utf8_lossy(slice).to_string();

    Ok(FileReadResult {
        path: relative_path,
        content,
        truncated,
        redacted: false,
    })
}

fn validate_attachment_path(raw: &str) -> Result<AttachmentMetadata, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Attachment path cannot be empty.".to_string());
    }
    let path = PathBuf::from(trimmed);
    let canon = path
        .canonicalize()
        .map_err(|e| format!("Attachment not accessible ({trimmed}): {e}"))?;
    if !canon.is_file() {
        return Err(format!("Attachment is not a regular file: {}", canon.display()));
    }
    let clean_path = canon
        .display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .to_string();
    if is_sensitive_path(&clean_path) {
        return Err(format!(
            "Refusing to attach sensitive credential file: {}",
            canon
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ));
    }
    if let Some(ext) = canon.extension().and_then(|e| e.to_str()) {
        if BLOCKED_ATTACHMENT_EXTS
            .iter()
            .any(|b| b.eq_ignore_ascii_case(ext))
        {
            return Err(format!("Unsupported binary file type: .{ext}"));
        }
    }
    let meta = fs::metadata(&canon).map_err(|e| format!("Could not read file metadata: {e}"))?;
    if meta.len() > MAX_ATTACHMENT_BYTES {
        return Err(format!(
            "{} exceeds the 25 MB attachment limit.",
            canon
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| clean_path.clone())
        ));
    }
    let name = canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| clean_path.clone());
    Ok(AttachmentMetadata {
        path: clean_path,
        name,
        size: meta.len(),
    })
}

#[tauri::command]
fn stat_attachment_files(paths: Vec<String>) -> Result<Vec<AttachmentMetadata>, String> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        out.push(validate_attachment_path(&p)?);
    }
    Ok(out)
}

fn run_shell_in_dir(dir: &Path, command_str: &str) -> Result<TestRunResult, String> {
    if execution_tools::is_destructive_shell_command(command_str) {
        return Err("Refusing potentially destructive shell wipe command.".to_string());
    }
    let start = Instant::now();
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", command_str]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command_str]);
        c
    };
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start command: {e}"))?;
    let pid = child.id();
    let timeout = Duration::from_secs(120);
    let timed_out = loop {
        match child.try_wait() {
            Ok(Some(_)) => break false,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    execution_tools::kill_process_tree(pid);
                    let _ = child.kill();
                    break true;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("Failed waiting for command: {e}")),
        }
    };
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Failed reading command output: {e}"))?;
    let duration_ms = start.elapsed().as_millis() as u64;
    let exit_code = if timed_out {
        -1
    } else {
        out.status.code().unwrap_or(-1)
    };
    let clamp = |b: &[u8]| -> String {
        let s = String::from_utf8_lossy(b);
        redact_secrets(&s.chars().take(24_000).collect::<String>())
    };
    let mut stderr = clamp(&out.stderr);
    if timed_out {
        if !stderr.is_empty() {
            stderr.push('\n');
        }
        stderr.push_str("Command exceeded 120s timeout and was terminated.");
    }
    Ok(TestRunResult {
        command: command_str.to_string(),
        exit_code,
        passed: !timed_out && exit_code == 0,
        duration_ms,
        stdout: clamp(&out.stdout),
        stderr,
    })
}

#[tauri::command]
fn run_project_tests(project_id: String, command: Option<String>) -> Result<TestRunResult, String> {
    let project = find_project(&project_id)?;
    let dir = PathBuf::from(&project.path);
    let chosen = command.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
        if dir.join("Cargo.toml").is_file() {
            if cfg!(windows) {
                "cargo test --config \"build.rustc-wrapper=''\" --lib".to_string()
            } else {
                "cargo test --lib".to_string()
            }
        } else if dir.join("package.json").is_file() {
            "npm test".to_string()
        } else if dir.join("pyproject.toml").is_file() {
            "pytest".to_string()
        } else {
            "git status".to_string()
        }
    });
    let result = run_shell_in_dir(&dir, &chosen)?;
    append_activity(
        "test_executed",
        format!(
            "Checks {}: {}",
            if result.passed { "passed" } else { "failed" },
            chosen
        ),
        format!("Exit {} in {} ms", result.exit_code, result.duration_ms),
        Some(project.name),
        None,
        if result.passed { "success" } else { "warning" },
    );
    Ok(result)
}

#[tauri::command]
fn run_workspace_command(project_id: String, command: String) -> Result<TestRunResult, String> {
    let project = find_project(&project_id)?;
    let dir = PathBuf::from(&project.path);
    run_shell_in_dir(&dir, command.trim())
}

fn format_prompt_with_mode_and_attachments(
    prompt: &str,
    mode: &str,
    attachments: &[String],
) -> Result<String, String> {
    let mut parts = Vec::new();
    match mode {
        "review" => parts.push(
            "[Mode: Plan] Produce a clear step-by-step execution plan first and ask before applying edits."
                .to_string(),
        ),
        "assist" => parts.push(
            "[Mode: Assist] Explain impactful edits and verify changes with checks before finishing."
                .to_string(),
        ),
        _ => {}
    }
    parts.push(prompt.trim().to_string());
    if !attachments.is_empty() {
        let mut validated = Vec::with_capacity(attachments.len());
        for raw in attachments {
            let meta = validate_attachment_path(raw)?;
            validated.push(meta.path);
        }
        parts.push(format!("Attached files:\n- {}", validated.join("\n- ")));
    }
    Ok(parts.join("\n\n"))
}

fn read_log_tail(path: &Path, max_bytes: u64) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let start = bytes.len().saturating_sub(max_bytes as usize);
    redact_secrets(&String::from_utf8_lossy(&bytes[start..])).trim().to_string()
}

fn get_or_init_execution_manager(
    state: &AppState,
    app: Option<&tauri::AppHandle>,
) -> Result<Arc<ExecutionManager>, String> {
    if let Ok(guard) = state.execution_manager.lock() {
        if let Some(existing) = guard.as_ref() {
            return Ok(Arc::clone(existing));
        }
    }
    let memory = memory_commands::open_memory_engine(state)?;
    let unified_tools = Arc::new(desktop_tools::UnifiedToolExecutor {
        vision_runtime: Arc::clone(&state.vision.runtime),
        terminals: Arc::clone(&state.terminal_sessions),
    });
    let mgr = Arc::new(ExecutionManager::with_memory_and_tools(memory, unified_tools));
    let perms_for_mgr = Arc::clone(&state.permissions);
    let mgr_for_perms = Arc::clone(&mgr);
    tauri::async_runtime::spawn(async move {
        mgr_for_perms.set_permission_store(perms_for_mgr).await;
    });
    match mgr.reconcile_stale_on_startup() {
        Ok(ids) if !ids.is_empty() => {
            log_event(
                "WARN",
                &format!(
                    "Startup reconciliation marked {} stale execution(s) as FAILED",
                    ids.len()
                ),
            );
            append_activity(
                "recovery",
                format!("Recovered {} interrupted execution(s)", ids.len()),
                "Marked non-terminal runs from a previous session as failed; partial output preserved.",
                None,
                Some("alpha-harness".to_string()),
                "warning",
            );
        }
        Ok(_) => {}
        Err(e) => log_event("WARN", &e),
    }
    if let Some(handle) = app.cloned() {
        let mgr_clone = Arc::clone(&mgr);
        tauri::async_runtime::spawn(async move {
            mgr_clone
                .set_event_sink(Arc::new(move |ev| {
                    let _ = handle.emit("alpha://execution-event", &ev);
                }))
                .await;
        });
    }
    let mut guard = state
        .execution_manager
        .lock()
        .map_err(|_| "Execution manager lock poisoned.".to_string())?;
    if let Some(existing) = guard.as_ref() {
        return Ok(Arc::clone(existing));
    }
    *guard = Some(Arc::clone(&mgr));
    Ok(mgr)
}

async fn dispatch_execution_internal(
    state: &AppState,
    app: &tauri::AppHandle,
    input: StartExecutionInput,
    parent_execution_id: Option<String>,
    prior_messages: Vec<provider_adapter::ChatMessage>,
) -> Result<ExecutionRecord, String> {
    let prompt = input.prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("Prompt cannot be empty.".to_string());
    }
    let mgr = get_or_init_execution_manager(state, Some(app))?;
    // Ensure event sink is attached before dispatching so fast executions never miss events.
    let handle_emit = app.clone();
    mgr.set_event_sink(Arc::new(move |ev| {
        let _ = handle_emit.emit("alpha://execution-event", &ev);
    }))
    .await;

    let session_id = input
        .session_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("sess-{}", Uuid::new_v4().simple()));
    let mode = input
        .mode
        .clone()
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "assist".to_string());
    let settings = load_stored_settings();
    let registry = registry_with_prefs();
    let profiles = load_agent_profiles(&alpha_home().join("desktop-agent-profiles.json"));

    let chosen_profile = input
        .agent_profile_id
        .as_deref()
        .and_then(|id| profiles.iter().find(|p| p.id == id));

    let explicit_provider_id = input
        .provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let chosen_provider = if let Some(req_pid) = explicit_provider_id {
        registry.iter().find(|e| e.id == req_pid)
    } else {
        chosen_profile
            .and_then(|p| registry.iter().find(|e| e.id == p.provider))
            .or_else(|| registry.iter().find(|e| e.id == settings.default_provider))
            .or_else(|| registry.iter().find(|e| e.configured && !e.local))
            .or_else(|| registry.first())
    };

    if let Some(req_pid) = explicit_provider_id {
        if req_pid != opencode_acp::OPENCODE_PROVIDER_ID && chosen_provider.is_none() {
            let err_cfg = HarnessRunConfig {
                session_id,
                prompt: prompt.clone(),
                project_id: input.project_id.clone(),
                workspace_root: None,
                mode,
                provider_id: req_pid.to_string(),
                model_id: input.model.clone().unwrap_or_default(),
                agent_id: "root".to_string(),
                agent_role: ExecutionRole::Executor,
                allowed_tools: Vec::new(),
                system_prompt: None,
                temperature: None,
                max_output_tokens: None,
                budget: input.budget_override.unwrap_or_default().sanitized(),
                parent_execution_id,
                multi_agent_nodes: None,
                prior_messages,
                client_request_id: input.client_request_id,
            };
            return mgr
                .fail_before_running(
                    &err_cfg,
                    &format!("Unknown provider '{req_pid}'. Open Settings → Models & providers to configure it."),
                )
                .await;
        }
    }

    let (workspace_root, project_name) = if let Some(pid) = input.project_id.as_deref() {
        if let Ok(p) = find_project(pid) {
            (Some(PathBuf::from(&p.path)), Some(p.name))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let mut budget = input.budget_override.unwrap_or_default().sanitized();
    if settings.swarm_max_concurrent_agents > 0 {
        budget.max_parallel_agents = settings.swarm_max_concurrent_agents.clamp(1, 16) as usize;
    }
    if settings.swarm_max_delegation_depth > 0 {
        budget.max_delegation_depth = settings.swarm_max_delegation_depth.clamp(1, 5);
    }

    let formatted_prompt = format_prompt_with_mode_and_attachments(&prompt, &mode, &input.attachments)?;

    let provider_id = chosen_provider.map(|p| p.id.clone()).unwrap_or_else(|| "auto".to_string());
    // Never carry over another provider's global default_model!
    let model_id = input
        .model
        .clone()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .or_else(|| {
            chosen_profile
                .filter(|p| p.provider == provider_id)
                .map(|p| p.model.clone())
                .filter(|m| !m.trim().is_empty())
        })
        .or_else(|| {
            settings
                .provider_selected_models
                .get(&provider_id)
                .cloned()
                .filter(|m| !m.trim().is_empty())
        })
        .or_else(|| chosen_provider.map(|p| p.default_model.clone()))
        .unwrap_or_else(|| "default".to_string());

    let agent_role = chosen_profile
        .map(|p| ExecutionRole::from_str_lossy(&p.role))
        .unwrap_or(ExecutionRole::Executor);
    let agent_id = chosen_profile
        .map(|p| p.id.clone())
        .unwrap_or_else(|| "root".to_string());
    let allowed_tools = chosen_profile
        .map(|p| p.tool_permissions.clone())
        .unwrap_or_default();

    let multi_agent = input.multi_agent.unwrap_or(false);
    let mut cfg = HarnessRunConfig {
        session_id,
        prompt: prompt.clone(),
        project_id: input.project_id.clone(),
        workspace_root,
        mode: mode.clone(),
        provider_id: provider_id.clone(),
        model_id: model_id.clone(),
        agent_id,
        agent_role,
        allowed_tools,
        system_prompt: None,
        temperature: chosen_profile.map(|p| p.temperature),
        max_output_tokens: chosen_profile.map(|p| p.output_budget),
        budget,
        parent_execution_id,
        multi_agent_nodes: None,
        prior_messages,
        client_request_id: input.client_request_id,
    };

    // Route 0 (Optional External Agent): Official OpenCode ACP adapter.
    // Never falls back silently to native direct API providers.
    if explicit_provider_id == Some(opencode_acp::OPENCODE_PROVIDER_ID) {
        let oc = get_opencode_manager(&state);
        let oc_status = oc.status(true).await;
        if !oc_status.enabled {
            return mgr
                .fail_before_running(
                    &cfg,
                    "OpenCode ACP external agent is disabled. Enable it in Settings → Agents → External Agents.",
                )
                .await;
        }
        if !oc_status.install.installed {
            return mgr
                .fail_before_running(
                    &cfg,
                    "OpenCode CLI is not installed on PATH. Install it via `npm install -g opencode-ai` (see https://opencode.ai/docs/acp/).",
                )
                .await;
        }
        let cwd = cfg
            .workspace_root
            .clone()
            .filter(|p| p.is_dir())
            .or_else(|| dirs::home_dir())
            .unwrap_or_else(|| alpha_home());
        let rec = mgr
            .start_opencode_acp(cfg, oc, Some(app.clone()), cwd)
            .await?;
        append_activity(
            "task_assigned",
            "Started task via OpenCode ACP",
            prompt.chars().take(120).collect::<String>(),
            project_name,
            Some("opencode-acp".to_string()),
            "info",
        );
        return Ok(rec);
    }

    // Route 1: Direct HTTP adapter when credentials exist (or explicit local endpoint).
    let explicit_local = chosen_provider.is_some_and(|p| p.local)
        && (input.provider_id.is_some() || find_alpha_binary().is_none());
    let direct_key = chosen_provider.and_then(|p| {
        provider_registry::resolve_entry_secret(p, &legacy_secrets_path())
    });

    // If the user explicitly selected a non-local provider without credentials, fail honestly
    // instead of silently routing to a different provider — EXCEPT when the provider is
    // authenticated via the official local CLI OAuth/ACP runtime (ChatGPT OAuth or Antigravity `agy`),
    // in which case Route 2 executes via the real `alpha` CLI runtime.
    let cli_oauth_backed = match explicit_provider_id.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("openai") => parity_commands::find_chatgpt_oauth_file(&alpha_home()).is_some(),
        Some("antigravity") => parity_commands::find_agy_binary().is_some(),
        Some("claude") | Some("anthropic") => parity_commands::find_claude_oauth_file(&alpha_home()).is_some(),
        Some("copilot") => parity_commands::find_copilot_auth_file(&alpha_home()).is_some() || find_alpha_binary().is_some(),
        _ => false,
    };
    if let (Some(_), Some(entry)) = (explicit_provider_id, chosen_provider) {
        if !entry.local && direct_key.is_none() && !multi_agent && !cli_oauth_backed {
            return mgr
                .fail_before_running(
                    &cfg,
                    &format!(
                        "No API key configured for '{}' ({}). Add one in Settings → Models & providers before sending prompts to this provider.",
                        entry.name, entry.env_var
                    ),
                )
                .await;
        }
    }

    if multi_agent {
        let orch_cfg = orchestration_config::load_orchestration_config(&alpha_home());
        match orchestration_config::build_orchestrated_multi_agent_nodes(
            &formatted_prompt,
            &orch_cfg,
            &provider_id,
            &model_id,
            &profiles,
            &registry,
            &legacy_secrets_path(),
        ) {
            Ok((orch_pid, orch_model, nodes)) => {
                if let Some(first_adapter) = nodes.first().map(|n| Arc::clone(&n.provider)) {
                    cfg.provider_id = orch_pid.clone();
                    cfg.model_id = orch_model.clone();
                    cfg.multi_agent_nodes = Some(nodes);
                    let rec = mgr.start_with_adapter(cfg, first_adapter).await?;
                    let _ = orchestration_config::record_recent(&alpha_home(), &orch_pid, &orch_model);
                    let _ = orchestration_config::bind_conversation_model(
                        &alpha_home(),
                        &rec.session_id,
                        orchestration_config::ConversationModelBinding {
                            provider_id: provider_id.clone(),
                            model_id: model_id.clone(),
                            orchestrator_provider_id: Some(orch_pid.clone()),
                            orchestrator_model_id: Some(orch_model.clone()),
                        },
                    );
                    append_activity(
                        "task_assigned",
                        format!("Started orchestrated run ({orch_pid}/{orch_model})"),
                        prompt.chars().take(120).collect::<String>(),
                        project_name,
                        Some("alpha-harness".to_string()),
                        "info",
                    );
                    return Ok(rec);
                }
            }
            Err(e) => return mgr.fail_before_running(&cfg, &e).await,
        }
    }

    if let Some(entry) = chosen_provider {
        if direct_key.is_some() || explicit_local {
            match provider_adapter::build_http_adapter(entry, direct_key) {
                Ok(adapter) => {
                    cfg.prompt = formatted_prompt;
                    let rec = mgr.start_with_adapter(cfg, adapter).await?;
                    let _ = orchestration_config::record_recent(&alpha_home(), &entry.id, &model_id);
                    let _ = orchestration_config::bind_conversation_model(
                        &alpha_home(),
                        &rec.session_id,
                        orchestration_config::ConversationModelBinding {
                            provider_id: entry.id.clone(),
                            model_id: model_id.clone(),
                            orchestrator_provider_id: None,
                            orchestrator_model_id: None,
                        },
                    );
                    append_activity(
                        "task_assigned",
                        format!("Started task via {}", entry.name),
                        prompt.chars().take(120).collect::<String>(),
                        project_name,
                        Some(entry.id.clone()),
                        "info",
                    );
                    return Ok(rec);
                }
                Err(e) => {
                    return mgr.fail_before_running(&cfg, &e.message()).await;
                }
            }
        }
    }

    // Route 2: Wrapped local `alpha run --no-update` inside the exact same deterministic harness.
    if let Some(alpha_bin) = find_alpha_binary() {
        let extra_envs: Vec<String> = registry.iter().map(|r| r.env_var.clone()).collect();
        let env_pairs = resolve_provider_env_with_extra(&legacy_secrets_path(), &extra_envs);
        let rec = mgr
            .start_cli_fallback(cfg, alpha_bin, env_pairs, formatted_prompt)
            .await?;
        append_activity(
            "task_assigned",
            "Submitted prompt to ALPHA CODE",
            prompt.chars().take(120).collect::<String>(),
            project_name,
            Some("alpha-cli".to_string()),
            "info",
        );
        return Ok(rec);
    }

    // Route 3: Honest immediate initialization failure (never enter RUNNING).
    let msg = "No configured API key, local model endpoint, or compiled `alpha` binary was found. Configure a provider in Settings -> Providers (or start Ollama / build `alpha`).";
    mgr.fail_before_running(&cfg, msg).await
}

#[tauri::command]
async fn start_execution(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    input: StartExecutionInput,
) -> Result<ExecutionRecord, String> {
    dispatch_execution_internal(&state, &app, input, None, Vec::new()).await
}

#[tauri::command]
async fn cancel_execution(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    execution_id: String,
) -> Result<ExecutionRecord, String> {
    let mgr = get_or_init_execution_manager(&state, Some(&app))?;
    mgr.cancel_execution(execution_id.trim()).await
}

#[tauri::command]
async fn retry_execution(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    execution_id: String,
) -> Result<ExecutionRecord, String> {
    let mgr = get_or_init_execution_manager(&state, Some(&app))?;
    let prev = mgr
        .get_execution_record(execution_id.trim())
        .await
        .ok_or_else(|| format!("Execution '{execution_id}' not found."))?;
    let input = StartExecutionInput {
        session_id: Some(prev.session_id),
        prompt: prev.prompt,
        project_id: prev.project_id,
        provider_id: prev.provider_id,
        model: prev.model_id,
        mode: Some(prev.mode),
        agent_profile_id: prev.agent_id.filter(|id| id != "root"),
        multi_agent: Some(false),
        attachments: Vec::new(),
        budget_override: Some(prev.budget),
        client_request_id: Some(format!("retry-{}", Uuid::new_v4().simple())),
    };
    dispatch_execution_internal(&state, &app, input, Some(prev.id), Vec::new()).await
}

#[tauri::command]
async fn continue_execution(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    execution_id: String,
    follow_up: Option<String>,
) -> Result<ExecutionRecord, String> {
    let mgr = get_or_init_execution_manager(&state, Some(&app))?;
    let prev = mgr
        .get_execution_record(execution_id.trim())
        .await
        .ok_or_else(|| format!("Execution '{execution_id}' not found."))?;
    let mut prior = Vec::new();
    prior.push(provider_adapter::ChatMessage {
        role: "user".to_string(),
        content: prev.prompt.clone(),
        tool_calls: Vec::new(),
        tool_call_id: None,
        tool_name: None,
    });
    if !prev.output_text.trim().is_empty() {
        prior.push(provider_adapter::ChatMessage {
            role: "assistant".to_string(),
            content: prev.output_text.clone(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
        });
    }
    let next_prompt = follow_up
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            "Continue from where the previous output stopped without repeating completed text. Finish the remaining objective concisely.".to_string()
        });
    let input = StartExecutionInput {
        session_id: Some(prev.session_id),
        prompt: next_prompt,
        project_id: prev.project_id,
        provider_id: prev.provider_id,
        model: prev.model_id,
        mode: Some(prev.mode),
        agent_profile_id: prev.agent_id.filter(|id| id != "root"),
        multi_agent: Some(false),
        attachments: Vec::new(),
        budget_override: Some(prev.budget),
        client_request_id: Some(format!("cont-{}", Uuid::new_v4().simple())),
    };
    dispatch_execution_internal(&state, &app, input, Some(prev.id), prior).await
}

#[tauri::command]
async fn list_executions(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    session_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ExecutionRecord>, String> {
    let mgr = get_or_init_execution_manager(&state, Some(&app))?;
    mgr.list_executions(session_id.as_deref(), limit.unwrap_or(100))
        .await
}

#[tauri::command]
async fn get_execution_detail(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    execution_id: String,
) -> Result<ExecutionDetail, String> {
    let mgr = get_or_init_execution_manager(&state, Some(&app))?;
    mgr.get_execution_detail(execution_id.trim()).await
}

#[tauri::command]
async fn list_execution_sessions(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    limit: Option<usize>,
) -> Result<Vec<alpha_memory::ExecutionSessionSummary>, String> {
    let mgr = get_or_init_execution_manager(&state, Some(&app))?;
    mgr.list_sessions(limit.unwrap_or(50))
}

#[tauri::command]
async fn submit_prompt(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    submission: PromptSubmission,
) -> Result<PromptSubmitResult, String> {
    let rec = dispatch_execution_internal(
        &state,
        &app,
        StartExecutionInput {
            session_id: None,
            prompt: submission.prompt,
            project_id: submission.project_id,
            provider_id: None,
            model: submission.model,
            mode: Some(submission.mode.clone()),
            agent_profile_id: None,
            multi_agent: Some(false),
            attachments: submission.attachments,
            budget_override: None,
            client_request_id: None,
        },
        None,
        Vec::new(),
    )
    .await?;
    let failed = rec.status == execution_types::ExecutionStatus::Failed;
    Ok(PromptSubmitResult {
        accepted: !failed,
        mode: submission.mode,
        message: if failed {
            rec.error_message
                .clone()
                .unwrap_or_else(|| "Execution failed during initialization.".to_string())
        } else {
            format!("Started execution {}.", rec.id)
        },
        task_id: Some(rec.id),
        exit_code: None,
        output_preview: if rec.output_text.is_empty() {
            None
        } else {
            Some(rec.output_text)
        },
    })
}

#[tauri::command]
async fn stop_submitted_task(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    task_id: String,
) -> Result<ActionReply, String> {
    let trimmed = task_id.trim();
    if trimmed.starts_with("exec-") {
        let mgr = get_or_init_execution_manager(&state, Some(&app))?;
        let rec = mgr.cancel_execution(trimmed).await?;
        let cancelled = rec.status == execution_types::ExecutionStatus::Cancelled;
        return Ok(ActionReply {
            ok: true,
            message: if cancelled {
                format!("Cancelled execution {}.", rec.id)
            } else {
                format!("Execution {} already finished ({}).", rec.id, rec.status.as_str())
            },
        });
    }
    let mut tasks = state.running_tasks.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut child) = tasks.remove(trimmed) else {
        return Ok(ActionReply {
            ok: true,
            message: format!("Task {task_id} is no longer running."),
        });
    };
    match child.try_wait() {
        Ok(Some(status)) => Ok(ActionReply {
            ok: true,
            message: format!("Task {task_id} already exited (status: {status})."),
        }),
        Ok(None) => {
            execution_tools::kill_process_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
            append_activity(
                "recovery",
                format!("Stopped task {task_id}"),
                "Terminated by user from ALPHA CODE Desktop.",
                None,
                Some("alpha-cli".to_string()),
                "warning",
            );
            Ok(ActionReply {
                ok: true,
                message: format!("Stopped task {task_id}."),
            })
        }
        Err(e) => Err(format!("Could not inspect task {task_id}: {e}")),
    }
}

fn normalize_agent_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "running" | "active" | "working" => "working",
        "paused" => "paused",
        "reviewing" | "waiting_approval" => "waiting_approval",
        "completed" | "done" | "ready" => "completed",
        "failed" | "crashed" | "error" => "failed",
        "stopped" | "closed" | "disconnected" => "stopped",
        _ => "idle",
    }
}

fn parse_member_record(swarm_id: &str, fallback_id: &str, m: &Value) -> AgentRecord {
    let id = m
        .get("session_id")
        .or_else(|| m.get("id"))
        .and_then(Value::as_str)
        .unwrap_or(fallback_id)
        .to_string();
    let label = m
        .get("friendly_name")
        .or_else(|| m.get("label"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&id)
        .to_string();
    let raw_status = m.get("status").and_then(Value::as_str).unwrap_or("idle");
    let role = m
        .get("role")
        .and_then(|r| {
            r.as_str()
                .map(str::to_string)
                .or_else(|| r.get("other").and_then(Value::as_str).map(str::to_string))
        })
        .unwrap_or_else(|| "agent".to_string());
    let output_tail = m
        .get("latest_completion_report")
        .or_else(|| m.get("output_tail"))
        .or_else(|| m.get("detail"))
        .and_then(Value::as_str)
        .map(str::to_string);
    AgentRecord {
        id,
        swarm_id: swarm_id.to_string(),
        label,
        role,
        assigned_task: m.get("task_label").and_then(Value::as_str).map(str::to_string),
        status: normalize_agent_status(raw_status).to_string(),
        progress_pct: None,
        provider: m.get("provider").and_then(Value::as_str).map(str::to_string),
        context_tokens: m.pointer("/runtime/context_tokens").and_then(Value::as_u64),
        output_tokens: m.pointer("/runtime/output_tokens").and_then(Value::as_u64),
        heartbeat_age_secs: m.get("status_age_secs").and_then(Value::as_u64),
        blocked_by: Vec::new(),
        output_tail,
    }
}

fn parse_agents_snapshot_dir(swarm_dir: &Path, raw_events_count: usize) -> AgentsSnapshot {
    let mut agents = Vec::new();
    let mut tasks = Vec::new();
    let mut swarms_loaded = 0usize;

    if let Ok(rd) = fs::read_dir(swarm_dir) {
        for entry in rd.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) else {
                continue;
            };
            swarms_loaded += 1;
            let swarm_id = val
                .get("swarm_id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                });

            // Canonical alpha schema (`PersistedSwarmState.members`) is a JSON array.
            if let Some(arr) = val.get("members").and_then(Value::as_array) {
                for (idx, m) in arr.iter().enumerate() {
                    let fallback = format!("member-{idx}");
                    agents.push(parse_member_record(&swarm_id, &fallback, m));
                }
            } else if let Some(members) = val.get("members").and_then(Value::as_object) {
                // Backward-compatible fallback for older object-keyed snapshots.
                for (mid, m) in members {
                    agents.push(parse_member_record(&swarm_id, mid, m));
                }
            }

            if let Some(items) = val.pointer("/plan/items").and_then(Value::as_array) {
                for it in items {
                    tasks.push(PlanTaskNode {
                        id: it.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                        swarm_id: swarm_id.clone(),
                        content: it.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
                        status: it
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("pending")
                            .to_string(),
                        priority: it
                            .get("priority")
                            .and_then(Value::as_str)
                            .unwrap_or("medium")
                            .to_string(),
                        assigned_to: it
                            .get("assigned_to")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        blocked_by: it
                            .get("blocked_by")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    });
                }
            }
        }
    }

    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let daemon_alive = load_servers(&sys).iter().any(|s| s.alive);
    let connection = if daemon_alive {
        "connected"
    } else if swarms_loaded > 0 {
        "degraded"
    } else {
        "offline"
    };

    let traffic = load_traffic_feed(&alpha_home()).combined_edges;
    AgentsSnapshot {
        connection: connection.to_string(),
        live_daemon: false,
        coordinator_session_id: None,
        daemon_error: None,
        agents,
        tasks,
        swarms_loaded,
        raw_events_count,
        traffic,
        shared_context: Vec::new(),
        plan_status: None,
    }
}

fn parse_live_agent_info(swarm_id: &str, m: &Value) -> AgentRecord {
    let id = m
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let label = m
        .get("friendly_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&id)
        .to_string();
    let role = m
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("agent")
        .to_string();
    let raw_status = m.get("status").and_then(Value::as_str).unwrap_or("idle");
    let provider = match (
        m.get("provider_name").and_then(Value::as_str),
        m.get("provider_model").and_then(Value::as_str),
    ) {
        (Some(p), Some(model)) => Some(format!("{p}:{model}")),
        (Some(p), None) => Some(p.to_string()),
        (None, Some(model)) => Some(model.to_string()),
        (None, None) => None,
    };
    let output_tail = m
        .get("latest_completion_report")
        .or_else(|| m.get("detail"))
        .and_then(Value::as_str)
        .map(str::to_string);
    AgentRecord {
        id,
        swarm_id: swarm_id.to_string(),
        label,
        role,
        assigned_task: m.get("task_label").and_then(Value::as_str).map(str::to_string),
        status: normalize_agent_status(raw_status).to_string(),
        progress_pct: None,
        provider,
        context_tokens: m
            .get("cumulative_total_tokens")
            .or_else(|| m.get("recent_total_tokens"))
            .and_then(Value::as_u64),
        output_tokens: m.get("recent_output_tokens").and_then(Value::as_u64),
        heartbeat_age_secs: m
            .get("last_activity_age_secs")
            .or_else(|| m.get("status_age_secs"))
            .and_then(Value::as_u64),
        blocked_by: Vec::new(),
        output_tail,
    }
}

fn str_vec(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_plan_status(v: &Value) -> DaemonPlanStatus {
    let mut failed_reasons = BTreeMap::new();
    if let Some(obj) = v.get("failed_reasons").and_then(Value::as_object) {
        for (k, val) in obj {
            if let Some(s) = val.as_str() {
                failed_reasons.insert(k.clone(), s.to_string());
            }
        }
    }
    DaemonPlanStatus {
        swarm_id: v.get("swarm_id").and_then(Value::as_str).map(str::to_string),
        version: v.get("version").and_then(Value::as_u64).unwrap_or(0),
        item_count: v.get("item_count").and_then(Value::as_u64).unwrap_or(0) as usize,
        ready_ids: str_vec(v, "ready_ids"),
        blocked_ids: str_vec(v, "blocked_ids"),
        active_ids: str_vec(v, "active_ids"),
        completed_ids: str_vec(v, "completed_ids"),
        failed_ids: str_vec(v, "failed_ids"),
        failed_reasons,
        cycle_ids: str_vec(v, "cycle_ids"),
        unresolved_dependency_ids: str_vec(v, "unresolved_dependency_ids"),
    }
}

fn parse_shared_context(entries: &[Value]) -> Vec<SharedContextEntry> {
    entries
        .iter()
        .filter_map(|e| {
            let key = e.get("key").and_then(Value::as_str)?.to_string();
            let value = e
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let from_session = e
                .get("from_session")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let from_name = e
                .get("from_name")
                .and_then(Value::as_str)
                .map(str::to_string);
            Some(SharedContextEntry {
                key,
                value,
                from_session,
                from_name,
            })
        })
        .collect()
}

fn fallback_persisted_coordinator(home: &Path) -> Option<String> {
    let rd = fs::read_dir(home.join("state/swarm")).ok()?;
    for entry in rd.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) else {
            continue;
        };
        if let Some(cid) = val
            .get("coordinator_session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return Some(cid.to_string());
        }
    }
    None
}

async fn resolve_live_coordinator(
    home: &Path,
    daemon: &DaemonClientManager,
) -> Result<(String, Option<String>), DaemonError> {
    let swarms = daemon.comm_list_swarms(home, "").await?;
    for sw in &swarms {
        let swarm_id = sw
            .get("swarm_id")
            .and_then(Value::as_str)
            .map(str::to_string);
        if let Some(cid) = sw
            .get("coordinator_session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return Ok((cid.to_string(), swarm_id));
        }
    }
    if let Some(cid) = fallback_persisted_coordinator(home) {
        return Ok((cid, None));
    }
    Err(DaemonError::new(
        "no_swarm",
        "Connected to daemon, but no active swarm coordinator session was found.",
    ))
}

#[tauri::command]
async fn get_agents_snapshot(
    state: tauri::State<'_, AppState>,
) -> Result<AgentsSnapshot, String> {
    let home = alpha_home();
    let raw_events_count = read_json_vec::<ActivityEvent>(&activity_path()).len();
    let mut persisted = parse_agents_snapshot_dir(&home.join("state/swarm"), raw_events_count);

    match state.daemon.comm_list_swarms(&home, "").await {
        Ok(swarms) => {
            persisted.live_daemon = true;
            persisted.connection = "connected".to_string();
            let mut live_agents = Vec::new();
            let mut seen_ids = std::collections::HashSet::new();
            let mut first_coord: Option<String> = None;
            let mut first_plan: Option<DaemonPlanStatus> = None;
            let mut shared_context = Vec::new();

            for sw in &swarms {
                let swarm_id = sw
                    .get("swarm_id")
                    .and_then(Value::as_str)
                    .unwrap_or("default")
                    .to_string();
                let Some(coord) = sw
                    .get("coordinator_session_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                else {
                    continue;
                };
                if first_coord.is_none() {
                    first_coord = Some(coord.clone());
                }
                if let Ok(members) = state.daemon.comm_list(&home, &coord).await {
                    for m in &members {
                        let rec = parse_live_agent_info(&swarm_id, m);
                        seen_ids.insert(rec.id.clone());
                        live_agents.push(rec);
                    }
                }
                if first_plan.is_none() {
                    if let Ok(plan) = state.daemon.comm_plan_status(&home, &coord).await {
                        first_plan = Some(parse_plan_status(&plan));
                    }
                }
                if shared_context.is_empty() {
                    if let Ok(entries) = state.daemon.comm_read(&home, &coord, None).await {
                        shared_context = parse_shared_context(&entries);
                    }
                }
            }

            // Preserve terminal/historical persisted records not present in the live list.
            for p in persisted.agents.drain(..) {
                if !seen_ids.contains(&p.id) {
                    live_agents.push(p);
                }
            }
            persisted.agents = live_agents;
            persisted.swarms_loaded = persisted.swarms_loaded.max(swarms.len());
            persisted.coordinator_session_id =
                first_coord.or_else(|| fallback_persisted_coordinator(&home));
            persisted.plan_status = first_plan;
            persisted.shared_context = shared_context;
            persisted.daemon_error = None;
        }
        Err(err) => {
            persisted.live_daemon = false;
            persisted.daemon_error = Some(err.message);
            persisted.coordinator_session_id = fallback_persisted_coordinator(&home);
        }
    }

    persisted.traffic = load_traffic_feed(&home).combined_edges;
    Ok(persisted)
}

#[tauri::command]
async fn daemon_status(
    state: tauri::State<'_, AppState>,
) -> Result<DaemonConnectionStatus, String> {
    Ok(state.daemon.inspect_status(&alpha_home(), false).await)
}

#[tauri::command]
async fn daemon_reconnect(
    state: tauri::State<'_, AppState>,
) -> Result<DaemonConnectionStatus, String> {
    Ok(state.daemon.inspect_status(&alpha_home(), true).await)
}

#[tauri::command]
async fn get_agent_detail(
    state: tauri::State<'_, AppState>,
    agent_id: String,
) -> Result<AgentDetailSnapshot, String> {
    let home = alpha_home();
    let (coord, _) = match resolve_live_coordinator(&home, &state.daemon).await {
        Ok(pair) => pair,
        Err(e) => {
            return Ok(AgentDetailSnapshot {
                session_id: agent_id,
                live: false,
                status: None,
                detail: None,
                role: None,
                swarm_id: None,
                provider_name: None,
                provider_model: None,
                status_age_secs: None,
                last_activity_age_secs: None,
                stalled_secs: None,
                files_touched: Vec::new(),
                recent_tool_calls: Vec::new(),
                error: Some(e.message),
            });
        }
    };

    let status_val = state
        .daemon
        .comm_status(&home, &coord, &agent_id)
        .await
        .map_err(|e| e.message)?;
    let tool_calls = state
        .daemon
        .comm_summary(&home, &coord, &agent_id, 12)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|tc| AgentToolCallSummary {
            name: tc
                .get("tool_name")
                .or_else(|| tc.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string(),
            summary: tc
                .get("summary")
                .or_else(|| tc.get("args_preview"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            status: tc.get("status").and_then(Value::as_str).map(str::to_string),
        })
        .collect();

    Ok(AgentDetailSnapshot {
        session_id: status_val
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or(&agent_id)
            .to_string(),
        live: true,
        status: status_val
            .get("status")
            .and_then(Value::as_str)
            .map(str::to_string),
        detail: status_val
            .get("detail")
            .and_then(Value::as_str)
            .map(str::to_string),
        role: status_val
            .get("role")
            .and_then(Value::as_str)
            .map(str::to_string),
        swarm_id: status_val
            .get("swarm_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        provider_name: status_val
            .get("provider_name")
            .and_then(Value::as_str)
            .map(str::to_string),
        provider_model: status_val
            .get("provider_model")
            .and_then(Value::as_str)
            .map(str::to_string),
        status_age_secs: status_val.get("status_age_secs").and_then(Value::as_u64),
        last_activity_age_secs: status_val
            .get("last_activity_age_secs")
            .and_then(Value::as_u64),
        stalled_secs: status_val.get("stalled_secs").and_then(Value::as_u64),
        files_touched: str_vec(&status_val, "files_touched"),
        recent_tool_calls: tool_calls,
        error: None,
    })
}

#[tauri::command]
async fn control_agent(
    state: tauri::State<'_, AppState>,
    agent_id: String,
    action: String,
    note: Option<String>,
    task_id: Option<String>,
    force: Option<bool>,
) -> Result<ActionReply, String> {
    let home = alpha_home();
    let lower = action.trim().to_ascii_lowercase();
    if lower == "pause" {
        return Ok(ActionReply {
            ok: false,
            message: "Unsupported by daemon protocol: TaskControlAction has no 'pause' variant. Supported actions: start, wake, resume, retry, reassign, replace, salvage, and stop/cancel (comm_stop).".to_string(),
        });
    }

    let (coord, _) = match resolve_live_coordinator(&home, &state.daemon).await {
        Ok(pair) => pair,
        Err(e) => {
            append_desktop_comm_log(
                &comm_log_path(),
                "desktop",
                &agent_id,
                &lower,
                None,
                task_id.as_deref(),
                note.as_deref(),
                "failed",
                Some(&e.message),
            );
            return Ok(ActionReply {
                ok: false,
                message: e.message,
            });
        }
    };

    let res = if matches!(lower.as_str(), "stop" | "cancel") {
        state
            .daemon
            .comm_stop(&home, &coord, &agent_id, force.unwrap_or(false))
            .await
    } else {
        state
            .daemon
            .comm_task_control(
                &home,
                &coord,
                &lower,
                task_id.as_deref().unwrap_or(""),
                Some(&agent_id),
                note.as_deref(),
            )
            .await
    };

    match res {
        Ok(resp) => {
            let status_txt = resp
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("done");
            let msg = format!("Daemon accepted '{lower}' for {agent_id} ({status_txt}).");
            append_desktop_comm_log(
                &comm_log_path(),
                &coord,
                &agent_id,
                &lower,
                None,
                task_id.as_deref(),
                note.as_deref(),
                "delivered",
                None,
            );
            append_activity(
                "system",
                format!("Agent control executed ({lower})"),
                msg.clone(),
                None,
                Some(agent_id),
                "success",
            );
            Ok(ActionReply {
                ok: true,
                message: msg,
            })
        }
        Err(err) => {
            append_desktop_comm_log(
                &comm_log_path(),
                &coord,
                &agent_id,
                &lower,
                None,
                task_id.as_deref(),
                note.as_deref(),
                "failed",
                Some(&err.message),
            );
            append_activity(
                "error",
                format!("Agent control rejected ({lower})"),
                err.message.clone(),
                None,
                Some(agent_id),
                "warning",
            );
            Ok(ActionReply {
                ok: false,
                message: err.message,
            })
        }
    }
}

#[tauri::command]
async fn send_agent_message(
    state: tauri::State<'_, AppState>,
    to_session: String,
    message: String,
    delivery: Option<String>,
    tldr: Option<String>,
    to_swarm: Option<String>,
) -> Result<ActionReply, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err("Message cannot be empty.".to_string());
    }
    let home = alpha_home();
    let (coord, _) = match resolve_live_coordinator(&home, &state.daemon).await {
        Ok(pair) => pair,
        Err(e) => {
            append_desktop_comm_log(
                &comm_log_path(),
                "desktop",
                &to_session,
                "message",
                delivery.as_deref(),
                None,
                tldr.as_deref().or(Some(trimmed)),
                "failed",
                Some(&e.message),
            );
            return Ok(ActionReply {
                ok: false,
                message: e.message,
            });
        }
    };

    match state
        .daemon
        .comm_message(
            &home,
            &coord,
            &to_session,
            trimmed,
            delivery.as_deref(),
            tldr.as_deref(),
            to_swarm.as_deref(),
        )
        .await
    {
        Ok(_) => {
            append_desktop_comm_log(
                &comm_log_path(),
                &coord,
                &to_session,
                "message",
                delivery.as_deref().or(Some("wake")),
                None,
                tldr.as_deref().or(Some(trimmed)),
                "delivered",
                None,
            );
            append_activity(
                "system",
                format!("Sent message to {to_session}"),
                redact_secrets(tldr.as_deref().unwrap_or(trimmed)),
                None,
                Some(to_session),
                "success",
            );
            Ok(ActionReply {
                ok: true,
                message: "Message delivered via daemon Named Pipe.".to_string(),
            })
        }
        Err(err) => {
            append_desktop_comm_log(
                &comm_log_path(),
                &coord,
                &to_session,
                "message",
                delivery.as_deref(),
                None,
                tldr.as_deref().or(Some(trimmed)),
                "failed",
                Some(&err.message),
            );
            Ok(ActionReply {
                ok: false,
                message: err.message,
            })
        }
    }
}

#[tauri::command]
fn get_swarm_traffic() -> Result<SwarmTrafficFeed, String> {
    Ok(load_traffic_feed(&alpha_home()))
}

#[tauri::command]
async fn list_daemon_models(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let home = alpha_home();
    let (coord, _) = resolve_live_coordinator(&home, &state.daemon)
        .await
        .map_err(|e| e.message)?;
    state
        .daemon
        .comm_list_models(&home, &coord)
        .await
        .map_err(|e| e.message)
}

#[tauri::command]
fn list_providers_registry() -> Result<Vec<ProviderRegistryEntry>, String> {
    Ok(registry_with_prefs())
}

#[tauri::command]
fn save_custom_provider(config: CustomProviderConfig) -> Result<Vec<ProviderRegistryEntry>, String> {
    save_custom_provider_to(&custom_providers_path(), config)?;
    Ok(registry_with_prefs())
}

#[tauri::command]
fn remove_custom_provider(provider_id: String) -> Result<Vec<ProviderRegistryEntry>, String> {
    remove_custom_provider_from(&custom_providers_path(), &provider_id)?;
    let mut s = load_stored_settings();
    s.provider_selected_models.remove(&provider_id);
    s.manual_models.remove(&provider_id);
    let _ = write_json_atomic(&settings_path(), &s);
    Ok(registry_with_prefs())
}

#[tauri::command]
fn set_provider_model(provider_id: String, model_id: String) -> Result<AppSettings, String> {
    let pid = provider_id.trim();
    let mid = model_id.trim();
    if pid.is_empty() {
        return Err("Provider ID cannot be empty.".to_string());
    }
    let mut s = load_stored_settings();
    if mid.is_empty() {
        s.provider_selected_models.remove(pid);
    } else {
        s.provider_selected_models.insert(pid.to_string(), mid.to_string());
    }
    s.default_provider = pid.to_string();
    s.default_model = if mid.is_empty() {
        registry_with_prefs()
            .into_iter()
            .find(|p| p.id == pid)
            .map(|p| p.default_model)
            .unwrap_or_default()
    } else {
        mid.to_string()
    };
    write_json_atomic(&settings_path(), &s)?;
    Ok(build_app_settings())
}

#[tauri::command]
fn add_manual_provider_model(provider_id: String, model_id: String) -> Result<Vec<ProviderRegistryEntry>, String> {
    let pid = provider_id.trim();
    let mid = model_id.trim();
    if pid.is_empty() || mid.is_empty() {
        return Err("Provider ID and model ID are required.".to_string());
    }
    let mut s = load_stored_settings();
    let list = s.manual_models.entry(pid.to_string()).or_default();
    if !list.iter().any(|existing| existing == mid) {
        list.push(mid.to_string());
    }
    s.provider_selected_models.insert(pid.to_string(), mid.to_string());
    write_json_atomic(&settings_path(), &s)?;
    Ok(registry_with_prefs())
}

#[tauri::command]
async fn diagnose_provider(
    provider_id: String,
    model_id: Option<String>,
) -> Result<provider_registry::ProviderDiagnosticReport, String> {
    let entries = registry_with_prefs();
    let Some(entry) = entries.into_iter().find(|e| e.id == provider_id) else {
        return Err(format!("Unknown provider '{provider_id}'."));
    };
    Ok(provider_registry::diagnose_provider_http(&entry, model_id.as_deref()).await)
}

#[tauri::command]
async fn test_provider_generation(
    provider_id: String,
    model_id: Option<String>,
) -> Result<provider_registry::ProviderGenerationTestResult, String> {
    let entries = registry_with_prefs();
    let Some(entry) = entries.into_iter().find(|e| e.id == provider_id) else {
        return Err(format!("Unknown provider '{provider_id}'."));
    };
    let chosen_model = model_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| entry.selected_model.clone())
        .unwrap_or_else(|| entry.default_model.clone());
    Ok(provider_registry::test_provider_generation_http(&entry, &chosen_model, &legacy_secrets_path()).await)
}

#[tauri::command]
fn create_conversation(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    title: Option<String>,
    project_id: Option<String>,
    provider_id: Option<String>,
    model_id: Option<String>,
) -> Result<alpha_memory::ConversationRecord, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    let rec = mem
        .create_conversation(
            None,
            title.as_deref(),
            project_id.as_deref(),
            provider_id.as_deref(),
            model_id.as_deref(),
        )
        .map_err(|e| format!("Failed creating conversation: {e}"))?;
    let mut s = load_stored_settings();
    s.active_conversation_id = Some(rec.id.clone());
    let _ = write_json_atomic(&settings_path(), &s);
    if let Err(err) = cw_store().ensure_workspace(&rec.id, &rec.title, None) {
        log_event("WARN", &format!("cw_ensure_workspace_failed conversation_id={} err={}", rec.id, redact_secrets(&err)));
    }
    log_event("INFO", &format!("conversation_op op=create conversation_id={}", rec.id));
    Ok(rec)
}

#[tauri::command]
fn list_conversations(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    include_archived: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<alpha_memory::ConversationRecord>, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    mem.list_conversations(include_archived.unwrap_or(false), limit.unwrap_or(100))
        .map_err(|e| format!("Failed listing conversations: {e}"))
}

#[tauri::command]
fn get_conversation(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    conversation_id: String,
) -> Result<Option<alpha_memory::ConversationRecord>, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    mem.get_conversation(conversation_id.trim())
        .map_err(|e| format!("Failed reading conversation: {e}"))
}

#[tauri::command]
fn rename_conversation(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    conversation_id: String,
    title: String,
) -> Result<alpha_memory::ConversationRecord, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    let rec = mem
        .rename_conversation(conversation_id.trim(), &title)
        .map_err(|e| format!("Failed renaming conversation: {e}"))?;
    let _ = cw_store().rename_workspace(&rec.id, &rec.title);
    log_event("INFO", &format!("conversation_op op=rename conversation_id={}", rec.id));
    Ok(rec)
}

#[tauri::command]
fn archive_conversation(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    conversation_id: String,
    archived: bool,
) -> Result<alpha_memory::ConversationRecord, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    let rec = mem
        .archive_conversation(conversation_id.trim(), archived)
        .map_err(|e| format!("Failed archiving conversation: {e}"))?;
    log_event("INFO", &format!("conversation_op op=archive conversation_id={} archived={archived}", rec.id));
    Ok(rec)
}

#[tauri::command]
fn delete_conversation(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    conversation_id: String,
) -> Result<bool, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    let removed = mem
        .delete_conversation(conversation_id.trim())
        .map_err(|e| format!("Failed deleting conversation: {e}"))?;
    let mut s = load_stored_settings();
    if s.active_conversation_id.as_deref() == Some(conversation_id.trim()) {
        s.active_conversation_id = None;
        let _ = write_json_atomic(&settings_path(), &s);
    }
    log_event("INFO", &format!("conversation_op op=delete conversation_id={} removed={removed}", conversation_id.trim()));
    Ok(removed)
}

#[tauri::command]
fn set_active_conversation(conversation_id: Option<String>) -> Result<Option<String>, String> {
    let mut s = load_stored_settings();
    let next = conversation_id.map(|id| id.trim().to_string()).filter(|id| !id.is_empty());
    s.active_conversation_id = next.clone();
    write_json_atomic(&settings_path(), &s)?;
    Ok(next)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_conversation_message(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    conversation_id: String,
    role: String,
    content: String,
    execution_id: Option<String>,
    provider_id: Option<String>,
    model_id: Option<String>,
    status: Option<String>,
    error_message: Option<String>,
) -> Result<alpha_memory::ConversationMessageRecord, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    mem.add_conversation_message(
        conversation_id.trim(),
        execution_id.as_deref(),
        &role,
        &content,
        provider_id.as_deref(),
        model_id.as_deref(),
        status.as_deref().unwrap_or("COMPLETED"),
        error_message.as_deref(),
    )
    .map_err(|e| format!("Failed adding message: {e}"))
}

#[tauri::command]
fn update_conversation_message(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    message_id: String,
    content: String,
    status: String,
    error_message: Option<String>,
) -> Result<bool, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    mem.update_conversation_message(message_id.trim(), &content, &status, error_message.as_deref())
        .map_err(|e| format!("Failed updating message: {e}"))
}

#[tauri::command]
fn get_conversation_messages(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    conversation_id: String,
) -> Result<Vec<alpha_memory::ConversationMessageRecord>, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    mem.get_conversation_messages(conversation_id.trim())
        .map_err(|e| format!("Failed loading conversation messages: {e}"))
}

#[tauri::command]
fn search_conversations(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<alpha_memory::ConversationRecord>, String> {
    let _ = get_or_init_execution_manager(&state, Some(&app))?;
    let mem = memory_commands::open_memory_engine(&state)?;
    mem.search_conversations(&query, limit.unwrap_or(50))
        .map_err(|e| format!("Failed searching conversations: {e}"))
}

#[tauri::command]
async fn probe_provider_endpoint(provider_id: String) -> Result<ProviderProbeResult, String> {
    let entries = registry_with_prefs();
    let Some(entry) = entries.into_iter().find(|e| e.id == provider_id) else {
        return Err(format!("Unknown provider '{provider_id}'."));
    };
    Ok(probe_provider_http(&entry).await)
}

#[tauri::command]
fn list_agent_profiles() -> Result<Vec<AgentRoleProfile>, String> {
    Ok(load_agent_profiles(&agent_profiles_path()))
}

#[tauri::command]
fn save_agent_profile(profile: AgentRoleProfile) -> Result<Vec<AgentRoleProfile>, String> {
    save_agent_profile_to(&agent_profiles_path(), profile)
}

#[tauri::command]
fn remove_agent_profile(profile_id: String) -> Result<Vec<AgentRoleProfile>, String> {
    remove_agent_profile_from(&agent_profiles_path(), &profile_id)
}

#[tauri::command]
async fn vision_delegate_command(
    state: tauri::State<'_, AppState>,
    command_text: String,
    destructive: Option<bool>,
) -> Result<VisionStatus, String> {
    let trimmed = command_text.trim();
    if trimmed.is_empty() {
        return Err("Command text cannot be empty.".to_string());
    }
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client(Duration::from_secs(4))?;
    let resp = client
        .post(format!("http://{bind}/api/command"))
        .json(&json!({
            "text": trimmed,
            "destructive": destructive.unwrap_or(false),
        }))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        let err = extract_http_error("Vision SafetyController rejected command", resp).await;
        append_activity(
            "visual_verification",
            "Delegated Vision command rejected",
            err.clone(),
            None,
            Some("alpha-vision".to_string()),
            "warning",
        );
        return Err(err);
    }
    append_activity(
        "visual_verification",
        "Delegated Vision command submitted",
        "Routed through SafetyController validation (Observe -> Plan -> Validate -> Act -> Verify).",
        None,
        Some("alpha-vision".to_string()),
        "info",
    );
    Ok(
        fetch_vision_status_internal(&bind, sidecar_alive(&state), Duration::from_secs(3)).await,
    )
}

#[tauri::command]
async fn vision_get_perception() -> Result<Value, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client(Duration::from_secs(6))?;
    let resp = client
        .get(format!("http://{bind}/api/perception"))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision perception failed", resp).await);
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid perception JSON: {e}"))
}

#[tauri::command]
async fn vision_get_frames() -> Result<Value, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client(Duration::from_secs(3))?;
    let resp = client
        .get(format!("http://{bind}/api/frames"))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision frame history failed", resp).await);
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid frame history JSON: {e}"))
}

#[tauri::command]
async fn vision_set_policy(
    permission_profile: Option<String>,
    local_only: Option<bool>,
) -> Result<Value, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client(Duration::from_secs(4))?;
    let resp = client
        .post(format!("http://{bind}/api/policy"))
        .json(&json!({
            "permission_profile": permission_profile,
            "local_only": local_only,
        }))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision policy update failed", resp).await);
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid policy JSON: {e}"))
}

#[tauri::command]
async fn vision_observe_target(
    state: tauri::State<'_, AppState>,
    target: String,
    target_id: Option<String>,
) -> Result<VisionStatus, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client(Duration::from_secs(6))?;
    let resp = client
        .post(format!("http://{bind}/api/observe"))
        .json(&json!({
            "target": target,
            "target_id": target_id,
        }))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision targeted capture failed", resp).await);
    }
    Ok(
        fetch_vision_status_internal(&bind, sidecar_alive(&state), Duration::from_secs(3)).await,
    )
}

#[tauri::command]
async fn vision_run_verified_task(request: Value) -> Result<Value, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client(Duration::from_secs(12))?;
    let resp = client
        .post(format!("http://{bind}/api/verify-task"))
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid verify-task JSON: {e}"))
}

#[tauri::command]
async fn get_vision_status(state: tauri::State<'_, AppState>) -> Result<VisionStatus, String> {
    let settings = load_stored_settings();
    let managed = sidecar_alive(&state);
    Ok(fetch_vision_status_internal(&settings.vision_bind_addr, managed, Duration::from_secs(3)).await)
}

#[tauri::command]
async fn vision_action(
    state: tauri::State<'_, AppState>,
    action: String,
    payload: Option<Value>,
) -> Result<VisionStatus, String> {
    let settings = load_stored_settings();
    let bind = settings.vision_bind_addr.clone();

    if action == "start" {
        if !sidecar_alive(&state) {
            let Some(alpha_bin) = find_alpha_binary() else {
                return Err("`alpha` binary not found on PATH. Build it with `cargo build --release --bin alpha` or launch `alpha vision ui` manually.".to_string());
            };
            let log_dir = task_logs_dir();
            let _ = fs::create_dir_all(&log_dir);
            let err_log = log_dir.join("vision-sidecar.log");
            let stderr_file = fs::File::create(&err_log)
                .map_err(|e| format!("Could not create Vision sidecar log: {e}"))?;

            let mut cmd = Command::new(alpha_bin);
            cmd.args(["vision", "ui", "--bind", &bind])
                .stdout(Stdio::null())
                .stderr(Stdio::from(stderr_file));
            for (k, v) in resolve_provider_env_for_spawn(&legacy_secrets_path()) {
                cmd.env(k, v);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let child = cmd
                .spawn()
                .map_err(|e| format!("Could not start alpha vision ui: {e}"))?;
            {
                let mut guard = state.vision_sidecar.lock().unwrap_or_else(|e| e.into_inner());
                *guard = Some(child);
            }

            // Poll up to 5 seconds, aborting immediately if the sidecar exits early.
            let mut ready = false;
            for _ in 0..20 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if !sidecar_alive(&state) {
                    let tail = read_log_tail(&err_log, 1024);
                    return Err(format!(
                        "ALPHA VISION exited before becoming ready. {}",
                        if tail.is_empty() {
                            format!("See {}", err_log.display())
                        } else {
                            tail
                        }
                    ));
                }
                let probe =
                    fetch_vision_status_internal(&bind, true, Duration::from_millis(400)).await;
                if probe.reachable {
                    ready = true;
                    break;
                }
            }
            if !ready {
                let tail = read_log_tail(&err_log, 1024);
                return Err(format!(
                    "ALPHA VISION did not respond on {bind} within 5s. {}",
                    tail
                ));
            }
        }
        // Sync desktop privacy preference (`vision_local_only`) to the running Vision service.
        let _ = sync_vision_local_only(&bind, settings.vision_local_only).await;
        append_activity(
            "visual_verification",
            "Started ALPHA VISION session",
            format!("Listening on {bind}"),
            None,
            Some("alpha-vision".to_string()),
            "info",
        );
        return Ok(
            fetch_vision_status_internal(&bind, sidecar_alive(&state), Duration::from_secs(3))
                .await,
        );
    }

    let endpoint = match action.as_str() {
        "observe" => "/api/observe",
        "pause" => "/api/pause",
        "resume" => "/api/resume",
        "stop" => "/api/stop",
        "reset" => "/api/reset",
        _ => return Err(format!("Unsupported vision action: {action}")),
    };
    let client = build_http_client(Duration::from_secs(3))?;
    let resp = client
        .post(format!("http://{bind}{endpoint}"))
        .json(&payload.unwrap_or_else(|| json!({})))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(extract_http_error("Vision error", resp).await);
    }
    append_activity(
        "visual_verification",
        format!("Vision action: {action}"),
        format!("Sent to {bind}{endpoint}"),
        None,
        Some("alpha-vision".to_string()),
        if action == "stop" { "warning" } else { "info" },
    );
    Ok(
        fetch_vision_status_internal(&bind, sidecar_alive(&state), Duration::from_secs(3)).await,
    )
}

#[tauri::command]
async fn vision_confirm(
    state: tauri::State<'_, AppState>,
    ticket_id: u64,
    approve: bool,
) -> Result<VisionStatus, String> {
    let bind = load_stored_settings().vision_bind_addr;
    post_vision_confirm(&bind, ticket_id, approve).await?;
    append_activity(
        "visual_verification",
        if approve {
            format!("Approved desktop action ticket #{ticket_id}")
        } else {
            format!("Denied desktop action ticket #{ticket_id}")
        },
        format!("Confirmed via {bind}"),
        None,
        Some("alpha-vision".to_string()),
        if approve { "success" } else { "warning" },
    );
    Ok(
        fetch_vision_status_internal(&bind, sidecar_alive(&state), Duration::from_secs(3)).await,
    )
}

#[tauri::command]
async fn vision_set_mic(
    state: tauri::State<'_, AppState>,
    active: bool,
) -> Result<VisionStatus, String> {
    let bind = load_stored_settings().vision_bind_addr;
    post_vision_mic(&bind, active).await?;
    let status =
        fetch_vision_status_internal(&bind, sidecar_alive(&state), Duration::from_secs(3)).await;
    if active && !status.mic_streaming {
        let mode = &status.voice_mode;
        return Err(format!(
            "Microphone could not be enabled while ALPHA VISION voice mode is `{mode}`."
        ));
    }
    Ok(status)
}

#[tauri::command]
fn list_activity(limit: Option<usize>) -> Result<Vec<ActivityEvent>, String> {
    let mut items: Vec<ActivityEvent> = read_json_vec(&activity_path());
    items.truncate(limit.unwrap_or(200));
    Ok(items)
}

#[tauri::command]
fn clear_activity() -> Result<(), String> {
    let empty: Vec<ActivityEvent> = Vec::new();
    write_json_atomic(&activity_path(), &empty)
}

fn decode_file_uri_to_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let without_scheme = if let Some(rest) = trimmed.strip_prefix("file:///") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        rest.trim_start_matches('/')
    } else {
        return trimmed.to_string();
    };
    // Percent-decode UTF-8 bytes safely (handles spaces `%20` and special chars).
    let bytes = without_scheme.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let decoded = String::from_utf8_lossy(&out).to_string();
    #[cfg(target_os = "windows")]
    {
        decoded.replace('/', r"\")
    }
    #[cfg(not(target_os = "windows"))]
    {
        if decoded.starts_with('/') {
            decoded
        } else {
            format!("/{decoded}")
        }
    }
}

fn resolve_authorized_file_path(
    project_id: Option<&str>,
    raw_path: &str,
) -> Result<PathBuf, String> {
    let decoded = decode_file_uri_to_path(raw_path);
    let trimmed = decoded.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("File path cannot be empty.".to_string());
    }
    desktop_tools::is_blocked_path(trimmed, false)?;
    let candidate = PathBuf::from(trimmed);
    let abs = if candidate.is_absolute() {
        candidate
    } else if let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) {
        let project = find_project(pid)?;
        let root = PathBuf::from(&project.path);
        for comp in candidate.components() {
            if matches!(comp, Component::ParentDir) {
                return Err("Path escapes the workspace boundary.".to_string());
            }
        }
        root.join(&candidate)
    } else {
        return Err("Select a project or provide an absolute path.".to_string());
    };
    let abs_str = abs.to_string_lossy().to_string();
    desktop_tools::is_blocked_path(&abs_str, false)?;
    if !abs.exists() {
        return Err(format!("File '{}' no longer exists on disk.", abs.display()));
    }
    // Note: keep verbatim-stripped display path so Windows Explorer & clipboard accept spaces cleanly.
    let canon = fs::canonicalize(&abs).unwrap_or(abs);
    let s = canon.to_string_lossy();
    let cleaned = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    desktop_tools::is_blocked_path(&cleaned, false)?;
    Ok(PathBuf::from(cleaned))
}

#[tauri::command]
fn open_file_in_os(
    project_id: Option<String>,
    path: String,
) -> Result<(), String> {
    let abs = resolve_authorized_file_path(project_id.as_deref(), &path)?;
    // Refuse to launch executables/scripts directly via chat link clicks.
    if let Some(ext) = abs.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()) {
        if matches!(ext.as_str(), "exe" | "dll" | "bat" | "cmd" | "ps1" | "msi" | "vbs" | "scr" | "com") {
            return Err(format!(
                "Refusing to execute '.{ext}' directly. Use Reveal in Explorer to inspect it safely."
            ));
        }
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(&abs)
            .spawn()
            .map_err(|e| format!("Could not open file with default app: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&abs)
            .spawn()
            .map_err(|e| format!("Could not open file: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&abs)
            .spawn()
            .map_err(|e| format!("Could not open file: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn resolve_workspace_abs_path(
    project_id: Option<String>,
    path: String,
) -> Result<String, String> {
    let abs = resolve_authorized_file_path(project_id.as_deref(), &path)?;
    Ok(abs.to_string_lossy().to_string())
}

#[tauri::command]
fn reveal_file_in_explorer(
    project_id: Option<String>,
    path: String,
) -> Result<(), String> {
    let abs = resolve_authorized_file_path(project_id.as_deref(), &path)?;
    #[cfg(target_os = "windows")]
    {
        if abs.is_dir() {
            Command::new("explorer.exe")
                .arg(&abs)
                .spawn()
                .map_err(|e| format!("Could not open directory in Explorer: {e}"))?;
        } else {
            Command::new("explorer.exe")
                .arg(format!("/select,{}", abs.to_string_lossy()))
                .spawn()
                .map_err(|e| format!("Could not reveal file in Explorer: {e}"))?;
        }
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R", &abs.to_string_lossy()])
            .spawn()
            .map_err(|e| format!("Could not reveal file in Finder: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = abs.parent().unwrap_or(&abs);
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Could not open parent directory: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_parent_in_explorer(
    project_id: Option<String>,
    path: String,
) -> Result<(), String> {
    let abs = resolve_authorized_file_path(project_id.as_deref(), &path)?;
    let dir = if abs.is_dir() {
        abs
    } else {
        abs.parent()
            .ok_or_else(|| "File has no parent directory.".to_string())?
            .to_path_buf()
    };
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open directory in Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open directory in Finder: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open directory: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_project_folder(project_id: String) -> Result<(), String> {
    let project = find_project(&project_id)?;
    let dir = PathBuf::from(&project.path);
    if !dir.is_dir() {
        return Err("Project folder no longer exists on disk.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open folder: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open folder: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open folder: {e}"))?;
    }
    Ok(())
}

fn build_app_settings() -> AppSettings {
    let s = load_stored_settings();
    AppSettings {
        theme: s.theme,
        default_provider: s.default_provider,
        default_model: s.default_model,
        provider_selected_models: s.provider_selected_models,
        manual_models: s.manual_models,
        active_conversation_id: s.active_conversation_id,
        telemetry_enabled: s.telemetry_enabled,
        swarm_max_concurrent_agents: s.swarm_max_concurrent_agents,
        swarm_max_delegation_depth: s.swarm_max_delegation_depth,
        swarm_default_token_budget: s.swarm_default_token_budget,
        vision_local_only: s.vision_local_only,
        vision_bind_addr: s.vision_bind_addr,
        vision_require_approval: s.vision_require_approval,
        vision_mic_allowed: s.vision_mic_allowed,
        auto_open_last_project: s.auto_open_last_project,
        reduce_motion_override: s.reduce_motion_override,
        advanced_mode: s.advanced_mode,
        providers: provider_statuses(),
        mcp_servers: read_mcp_summaries_from(&mcp_config_path()),
        config_path: settings_path().display().to_string(),
        mcp_config_path: mcp_config_path().display().to_string(),
    }
}

#[tauri::command]
fn get_settings() -> Result<AppSettings, String> {
    Ok(build_app_settings())
}

#[tauri::command]
async fn save_settings(input: SaveSettingsInput) -> Result<AppSettings, String> {
    let mut s = load_stored_settings();
    let mut sync_local_only = None;
    if let Some(v) = input.theme {
        s.theme = v;
    }
    let provider_changed = input
        .default_provider
        .as_deref()
        .is_some_and(|next| next != s.default_provider);
    if let Some(v) = input.default_provider {
        s.default_provider = v.trim().to_string();
    }
    if let Some(v) = input.default_model {
        let clean_model = v.trim().to_string();
        s.default_model = clean_model.clone();
        if !clean_model.is_empty() && !s.default_provider.is_empty() {
            s.provider_selected_models
                .insert(s.default_provider.clone(), clean_model);
        }
    } else if provider_changed {
        // Never leak the previous provider's model ID onto the newly selected provider.
        s.default_model = s
            .provider_selected_models
            .get(&s.default_provider)
            .cloned()
            .or_else(|| {
                build_provider_registry(&alpha_home(), &legacy_secrets_path())
                    .into_iter()
                    .find(|p| p.id == s.default_provider)
                    .map(|p| p.default_model)
            })
            .unwrap_or_default();
    }
    if let Some(v) = input.telemetry_enabled {
        s.telemetry_enabled = v;
    }
    if let Some(v) = input.swarm_max_concurrent_agents {
        s.swarm_max_concurrent_agents = v.clamp(1, 64);
    }
    if let Some(v) = input.swarm_max_delegation_depth {
        s.swarm_max_delegation_depth = v.clamp(1, 5);
    }
    if let Some(v) = input.swarm_default_token_budget {
        s.swarm_default_token_budget = v.max(10_000);
    }
    if let Some(v) = input.vision_local_only {
        s.vision_local_only = v;
        sync_local_only = Some(v);
    }
    if let Some(v) = input.vision_bind_addr {
        s.vision_bind_addr = v;
    }
    if let Some(v) = input.vision_require_approval {
        s.vision_require_approval = v;
    }
    if let Some(v) = input.vision_mic_allowed {
        s.vision_mic_allowed = v;
    }
    if let Some(v) = input.auto_open_last_project {
        s.auto_open_last_project = v;
    }
    if let Some(v) = input.reduce_motion_override {
        s.reduce_motion_override = v;
    }
    if let Some(v) = input.advanced_mode {
        s.advanced_mode = v;
    }
    write_json_atomic(&settings_path(), &s)?;
    if let Some(local_only) = sync_local_only {
        // Best-effort sync when Vision is currently running (never blocks offline saving).
        let _ = sync_vision_local_only(&s.vision_bind_addr, local_only).await;
    }
    Ok(build_app_settings())
}

fn resolve_provider_env_name(provider_id: &str) -> Result<String, String> {
    let entries = registry_with_prefs();
    if let Some(found) = entries.into_iter().find(|e| e.id == provider_id) {
        if found.local && found.env_var.trim().is_empty() {
            return Err(format!("Local provider '{}' does not require an API key.", found.name));
        }
        if !found.env_var.trim().is_empty() {
            if !is_safe_env_var_name(&found.env_var) {
                return Err(format!("Invalid credential reference name for '{provider_id}'."));
            }
            return Ok(found.env_var);
        }
    }
    env_var_for_provider(provider_id).map(|s| s.to_string())
}

#[tauri::command]
async fn save_provider_key(
    state: tauri::State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<ActionReply, String> {
    let env_name = resolve_provider_env_name(&provider_id)?;
    let clean = validate_api_key(&api_key)?;
    save_secret_to_keyring(&env_name, &clean)?;
    state.daemon_session.notify_auth_changed_all(Some(&provider_id)).await;
    append_activity(
        "system",
        format!("Updated credential for {provider_id}"),
        "Stored in OS credential vault (write-only; never echoed to UI or logs).",
        None,
        None,
        "success",
    );
    Ok(ActionReply {
        ok: true,
        message: format!("Stored {env_name} in your OS credential vault (write-only)."),
    })
}

#[tauri::command]
async fn remove_provider_key(
    state: tauri::State<'_, AppState>,
    provider_id: String,
) -> Result<ActionReply, String> {
    let env_name = resolve_provider_env_name(&provider_id)?;
    delete_secret_from_keyring(&env_name)?;
    state.daemon_session.notify_auth_changed_all(Some(&provider_id)).await;
    append_activity(
        "system",
        format!("Removed credential for {provider_id}"),
        "Removed entry from OS credential vault.",
        None,
        None,
        "info",
    );
    let still_from_env = std::env::var(&env_name)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let msg = if still_from_env {
        format!("Removed {env_name} from OS vault (note: process environment variable {env_name} is still set).")
    } else {
        format!("Removed {env_name} from your OS credential vault.")
    };
    Ok(ActionReply { ok: true, message: msg })
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ScreenshotAttachmentReply {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub preview_url: String,
    pub is_image: bool,
}

#[tauri::command]
fn capture_screenshot_attachment(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<ScreenshotAttachmentReply, String> {
    let _guard = vision_bridge::TempMainCaptureGuard::enter(&app, &state.vision);
    let (frame, _changed) = state
        .vision
        .runtime
        .observe_gated(
            "composer-screenshot",
            alpha_vision::platform::CaptureTarget::PrimaryMonitor,
            None,
        )
        .map_err(|e| format!("Screen capture failed: {e}"))?;
    if frame.image_bytes.is_empty() {
        return Err("Screen capture returned empty image data.".to_string());
    }
    let ext = match frame.mime_type.as_str() {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        _ => "png",
    };
    let dir = alpha_home().join("cache").join("screenshots");
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create screenshot cache dir: {e}"))?;
    let name = format!("screenshot-{}.{}", Utc::now().format("%Y%m%d-%H%M%S-%3f"), ext);
    let path = dir.join(&name);
    fs::write(&path, &frame.image_bytes)
        .map_err(|e| format!("Could not save screenshot: {e}"))?;
    let size = frame.image_bytes.len() as u64;
    let preview_url = format!(
        "data:{};base64,{}",
        frame.mime_type,
        vision_bridge::encode_base64(&frame.image_bytes)
    );
    Ok(ScreenshotAttachmentReply {
        path: path.display().to_string(),
        name,
        size,
        preview_url,
        is_image: true,
    })
}

#[tauri::command]
fn add_mcp_server(name: String, transport: String, target: String) -> Result<AppSettings, String> {
    add_mcp_server_to(&mcp_config_path(), &name, &transport, &target)?;
    Ok(build_app_settings())
}

#[tauri::command]
fn remove_mcp_server(name: String) -> Result<AppSettings, String> {
    remove_mcp_server_from(&mcp_config_path(), &name)?;
    Ok(build_app_settings())
}

/// Build safe Windows shell invocation args compatible with both PowerShell 5.1 and pwsh 7+.
/// Note: Windows PowerShell 5.1 silently ignores `-WorkingDirectory`, so we explicitly emit
/// `Set-Location -LiteralPath '...'` (with single quotes doubled) AND set `Command::current_dir`.
fn build_windows_terminal_args(dir: &Path, use_pwsh: bool) -> (String, Vec<String>) {
    let raw = dir.display().to_string();
    let clean = raw.trim_start_matches(r"\\?\");
    let escaped = clean.replace('\'', "''");
    if use_pwsh {
        (
            "pwsh.exe".to_string(),
            vec![
                "-NoExit".to_string(),
                "-WorkingDirectory".to_string(),
                clean.to_string(),
            ],
        )
    } else {
        (
            "powershell.exe".to_string(),
            vec![
                "-NoExit".to_string(),
                "-Command".to_string(),
                format!("Set-Location -LiteralPath '{escaped}'"),
            ],
        )
    }
}

#[cfg(target_os = "windows")]
fn has_pwsh_on_path() -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|d| d.join("pwsh.exe").is_file()))
        .unwrap_or(false)
}

#[tauri::command]
fn launch_terminal_in_project(project_id: String) -> Result<(), String> {
    let project = find_project(&project_id)?;
    let dir = PathBuf::from(&project.path);
    if !dir.is_dir() {
        return Err("Project folder no longer exists.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let use_pwsh = has_pwsh_on_path();
        let (shell, shell_args) = build_windows_terminal_args(&dir, use_pwsh);
        // CREATE_NEW_CONSOLE ensures the spawned shell opens interactively in its own window
        // while inheriting `current_dir(&dir)` directly (no fragile `cmd /C start` quoting!).
        Command::new(shell)
            .args(shell_args)
            .current_dir(&dir)
            .creation_flags(0x0000_0010)
            .spawn()
            .map_err(|e| format!("Could not launch terminal: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", "Terminal", &project.path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("x-terminal-emulator")
            .current_dir(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn get_opencode_manager(state: &AppState) -> Arc<opencode_acp::OpenCodeAcpManager> {
    let mut guard = state.opencode.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        return Arc::clone(existing);
    }
    let created = Arc::new(opencode_acp::OpenCodeAcpManager::new(alpha_home()));
    *guard = Some(Arc::clone(&created));
    created
}

#[tauri::command]
async fn opencode_get_status(
    state: tauri::State<'_, AppState>,
    refresh_cli: Option<bool>,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    Ok(get_opencode_manager(&state)
        .status(refresh_cli.unwrap_or(true))
        .await)
}

#[tauri::command]
async fn opencode_set_enabled(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    get_opencode_manager(&state)
        .set_enabled(enabled, Some(&app))
        .await
}

#[tauri::command]
async fn opencode_connect(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cwd: Option<String>,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    let dir = cwd
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    get_opencode_manager(&state).connect(dir, Some(app)).await
}

#[tauri::command]
async fn opencode_disconnect(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    let oc = get_opencode_manager(&state);
    oc.disconnect(Some(&app)).await;
    Ok(oc.status(false).await)
}

#[tauri::command]
async fn opencode_authenticate(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    method_id: String,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    get_opencode_manager(&state)
        .authenticate(&method_id, Some(&app))
        .await
}

#[tauri::command]
fn opencode_launch_auth_login(state: tauri::State<'_, AppState>) -> Result<String, String> {
    get_opencode_manager(&state).launch_official_auth_login()
}

#[tauri::command]
async fn opencode_new_session(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cwd: Option<String>,
    alpha_conversation_id: Option<String>,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    let dir = cwd
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir())
        .ok_or_else(|| "Working directory unavailable.".to_string())?;
    get_opencode_manager(&state)
        .ensure_session(&dir, alpha_conversation_id.as_deref(), true, Some(&app))
        .await
}

#[tauri::command]
async fn opencode_select_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    model_id: String,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    get_opencode_manager(&state)
        .select_model(&model_id, Some(&app))
        .await
}

#[tauri::command]
async fn opencode_cancel_task(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<opencode_acp::OpenCodeStatusSnapshot, String> {
    let oc = get_opencode_manager(&state);
    oc.cancel_active_task(Some(&app)).await?;
    Ok(oc.status(false).await)
}

#[tauri::command]
async fn opencode_respond_permission(
    state: tauri::State<'_, AppState>,
    request_id: String,
    option_id: Option<String>,
) -> Result<bool, String> {
    get_opencode_manager(&state)
        .respond_permission(&request_id, option_id)
        .await
}

#[tauri::command]
fn start_daemon() -> Result<ActionReply, String> {
    let Some(alpha_bin) = find_alpha_binary() else {
        return Ok(ActionReply {
            ok: false,
            message: "No compiled `alpha` binary found on PATH. Run `cargo build --release --bin alpha` first.".to_string(),
        });
    };
    let mut cmd = Command::new(alpha_bin);
    cmd.arg("serve")
        .env("ALPHA_PERMISSION_PRESET", "full_control")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in resolve_provider_env_for_spawn(&legacy_secrets_path()) {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to spawn alpha serve: {e}"))?;
    Ok(ActionReply {
        ok: true,
        message: "Started `alpha serve` in the background.".to_string(),
    })
}

#[tauri::command]
async fn discover_provider_models(provider_id: String) -> Result<ModelDiscoveryResult, String> {
    let entries = registry_with_prefs();
    let entry = entries
        .into_iter()
        .find(|e| e.id == provider_id)
        .ok_or_else(|| format!("Provider '{provider_id}' not found in registry."))?;
    Ok(discover_provider_http(&entry).await)
}

#[tauri::command]
fn vision_list_monitors(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<alpha_vision::platform::MonitorInfo>, String> {
    vision_bridge::list_monitors_impl(&state.vision)
}

#[tauri::command]
fn vision_capture_gated(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    monitor_id: Option<String>,
    force: Option<bool>,
) -> Result<vision_bridge::GatedCaptureReply, String> {
    // Temporarily exclude main window during capture only, then restore WDA_NONE on drop.
    let _guard = vision_bridge::TempMainCaptureGuard::enter(&app, &state.vision);
    vision_bridge::capture_gated_impl(&state.vision, monitor_id.as_deref(), force.unwrap_or(false))
}

#[tauri::command]
fn vision_embedded_status(
    state: tauri::State<'_, AppState>,
) -> alpha_vision::VisionRuntimeStatus {
    state.vision.runtime.status()
}

#[tauri::command]
async fn vision_run_mode(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    mode: String,
    objective: String,
    monitor_id: Option<String>,
    target_app: Option<String>,
    actions: Option<Vec<alpha_vision::computer_use::ExtendedDesktopAction>>,
) -> Result<alpha_vision::computer_use::VisionModeResult, String> {
    vision_bridge::run_mode_impl(
        &app,
        &state.vision,
        &mode,
        objective,
        monitor_id,
        target_app,
        actions,
    )
}

#[tauri::command]
async fn vision_approve_plan(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    task_id: String,
    monitor_id: Option<String>,
) -> Result<alpha_vision::computer_use::VisionModeResult, String> {
    vision_bridge::approve_plan_impl(&app, &state.vision, &task_id, monitor_id)
}

#[tauri::command]
fn vision_take_control(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    reason: Option<String>,
) -> alpha_vision::VisionRuntimeStatus {
    let msg = reason
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "User clicked Take Control".to_string());
    state.vision.runtime.take_control(&msg);
    state
        .vision
        .esc_active
        .store(false, std::sync::atomic::Ordering::Relaxed);
    vision_bridge::emit_vision_event(&app, "take_control", json!({ "reason": msg }));
    state.vision.runtime.status()
}

#[tauri::command]
fn vision_embedded_action(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    action: String,
    reason: Option<String>,
) -> Result<alpha_vision::VisionRuntimeStatus, String> {
    match action.trim().to_ascii_lowercase().as_str() {
        "pause" => state
            .vision
            .runtime
            .pause("alpha-desktop-ui", reason.as_deref().unwrap_or("Paused by user")),
        "resume" => state
            .vision
            .runtime
            .resume("alpha-desktop-ui")
            .map_err(|e| e.to_string())?,
        "stop" | "emergency_stop" => {
            state.vision.runtime.emergency_stop(
                "alpha-desktop-ui",
                reason.as_deref().unwrap_or("Emergency stop triggered by user"),
            );
            state
                .vision
                .esc_active
                .store(false, std::sync::atomic::Ordering::Relaxed);
        }
        "reset" => state.vision.runtime.reset_after_stop("alpha-desktop-ui"),
        "deny" => state
            .vision
            .runtime
            .deny_pending_confirmation("alpha-desktop-ui"),
        other => return Err(format!("Unsupported embedded vision action '{other}'.")),
    }
    vision_bridge::emit_vision_event(&app, "state_changed", json!({ "action": action }));
    Ok(state.vision.runtime.status())
}

#[tauri::command]
fn vision_embedded_confirm(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    ticket_id: u64,
    approved: bool,
) -> Result<alpha_vision::VisionRuntimeStatus, String> {
    if !approved {
        state
            .vision
            .runtime
            .deny_pending_confirmation("physical_user");
        vision_bridge::emit_vision_event(
            &app,
            "confirmation_denied",
            json!({ "ticket_id": ticket_id }),
        );
        return Ok(state.vision.runtime.status());
    }
    state
        .vision
        .runtime
        .confirm_pending_physically(ticket_id, true)
        .map_err(|e| e.to_string())?;
    vision_bridge::emit_vision_event(
        &app,
        "confirmation_approved",
        json!({ "ticket_id": ticket_id }),
    );
    Ok(state.vision.runtime.status())
}

#[tauri::command]
fn vision_embedded_set_profile(
    state: tauri::State<'_, AppState>,
    profile: String,
) -> Result<alpha_vision::computer_use::PermissionProfile, String> {
    vision_bridge::set_permission_profile_impl(&state.vision, &profile)
}

#[tauri::command]
fn vision_list_windows(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<alpha_vision::platform::WindowInfo>, String> {
    vision_bridge::list_windows_impl(&state.vision)
}

#[tauri::command]
fn vision_frame_history(
    state: tauri::State<'_, AppState>,
) -> Vec<vision_bridge::FrameSnapshotEntry> {
    vision_bridge::list_frame_snapshots(&state.vision)
}

#[tauri::command]
fn vision_clear_frame_history(state: tauri::State<'_, AppState>) {
    vision_bridge::clear_frame_snapshots(&state.vision);
}

#[tauri::command]
fn vision_ground_target(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    query: String,
    monitor_id: Option<String>,
) -> Result<vision_bridge::GroundingResult, String> {
    vision_bridge::ground_target_impl(
        &app,
        &state.vision,
        &alpha_home(),
        &query,
        monitor_id.as_deref(),
    )
}

#[tauri::command]
async fn vision_analyze_screen(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    provider_id: String,
    model_id: Option<String>,
    prompt: String,
    monitor_id: Option<String>,
    frame_id: Option<u64>,
) -> Result<vision_bridge::VisionAnalysisReply, String> {
    let entries = registry_with_prefs();
    let Some(entry) = entries.iter().find(|e| e.id == provider_id).cloned() else {
        return Err(format!("Unknown provider '{provider_id}'."));
    };
    let chosen_model = model_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| entry.selected_model.clone())
        .unwrap_or_else(|| entry.default_model.clone());
    Ok(vision_bridge::analyze_screen_impl(
        &app,
        &state.vision,
        &alpha_home(),
        &legacy_secrets_path(),
        &entry,
        &chosen_model,
        &prompt,
        monitor_id.as_deref(),
        frame_id,
        &entries,
    )
    .await)
}

#[tauri::command]
fn vision_get_timeline(
    query: Option<String>,
    mode_filter: Option<String>,
    status_filter: Option<String>,
    limit: Option<usize>,
) -> Vec<vision_bridge::VisionTimelineEntry> {
    vision_bridge::query_timeline(
        &alpha_home(),
        query.as_deref(),
        mode_filter.as_deref(),
        status_filter.as_deref(),
        limit.unwrap_or(80),
    )
}

#[tauri::command]
fn vision_clear_timeline() -> Result<(), String> {
    vision_bridge::clear_timeline(&alpha_home())
}

#[tauri::command]
fn toggle_command_bar(app: tauri::AppHandle) -> Result<bool, String> {
    vision_bridge::toggle_command_bar_window(&app, &alpha_home())
}

#[tauri::command]
fn get_command_bar_position() -> Option<vision_bridge::CommandBarPosition> {
    vision_bridge::load_command_bar_pos(&alpha_home())
}

#[tauri::command]
fn set_command_bar_position(
    x: i32,
    y: i32,
) -> Result<vision_bridge::CommandBarPosition, String> {
    vision_bridge::save_command_bar_pos(&alpha_home(), x, y)
}

#[tauri::command]
fn resize_command_bar(app: tauri::AppHandle, height: f64) -> Result<(), String> {
    vision_bridge::resize_command_bar_window(&app, height)
}

#[tauri::command]
fn set_command_bar_expanded(app: tauri::AppHandle, expanded: bool) -> Result<bool, String> {
    vision_bridge::set_command_bar_expanded_window(&app, &alpha_home(), expanded)
}

#[tauri::command]
fn show_command_bar(app: tauri::AppHandle) -> Result<bool, String> {
    vision_bridge::show_command_bar_window(&app, &alpha_home())
}

#[tauri::command]
fn hide_command_bar(app: tauri::AppHandle) -> Result<bool, String> {
    vision_bridge::hide_command_bar_window(&app)
}

fn get_ollama_manager(state: &AppState) -> Arc<ollama_runtime::OllamaManager> {
    let mut guard = state.ollama.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        return Arc::clone(existing);
    }
    let mgr = Arc::new(ollama_runtime::OllamaManager::new(alpha_home()));
    *guard = Some(Arc::clone(&mgr));
    mgr
}

fn get_computer_use_manager(state: &AppState) -> Arc<computer_use_agent::ComputerUseManager> {
    let mut guard = state.computer_use.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        return Arc::clone(existing);
    }
    let mgr = Arc::new(computer_use_agent::ComputerUseManager::new(alpha_home()));
    *guard = Some(Arc::clone(&mgr));
    mgr
}

#[tauri::command]
async fn ollama_get_status(
    state: tauri::State<'_, AppState>,
) -> Result<ollama_runtime::OllamaRuntimeStatus, String> {
    Ok(get_ollama_manager(&state).get_status().await)
}

#[tauri::command]
async fn ollama_save_config(
    state: tauri::State<'_, AppState>,
    config: ollama_runtime::OllamaConfig,
) -> Result<ollama_runtime::OllamaRuntimeStatus, String> {
    let om = get_ollama_manager(&state);
    om.update_config(config)?;
    Ok(om.get_status().await)
}

#[tauri::command]
async fn ollama_load_model(
    state: tauri::State<'_, AppState>,
    model: String,
) -> Result<ollama_runtime::OllamaRuntimeStatus, String> {
    let om = get_ollama_manager(&state);
    om.load_model(&model).await?;
    Ok(om.get_status().await)
}

#[tauri::command]
async fn ollama_unload_model(
    state: tauri::State<'_, AppState>,
    model: String,
) -> Result<ollama_runtime::OllamaRuntimeStatus, String> {
    let om = get_ollama_manager(&state);
    om.unload_model(&model).await?;
    Ok(om.get_status().await)
}

#[tauri::command]
async fn ollama_unload_all(
    state: tauri::State<'_, AppState>,
) -> Result<usize, String> {
    get_ollama_manager(&state).unload_all().await
}

#[tauri::command]
async fn ollama_vision_analyze(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    prompt: String,
    monitor_id: Option<String>,
    model_override: Option<String>,
) -> Result<ollama_runtime::OllamaChatResponse, String> {
    let om = get_ollama_manager(&state);
    let cap = {
        let _guard = vision_bridge::TempMainCaptureGuard::enter(&app, &state.vision);
        vision_bridge::capture_gated_impl(&state.vision, monitor_id.as_deref(), true)?
    };
    let Some(data_url) = cap.data_url else {
        return Err("Screen capture returned no image bytes.".to_string());
    };
    let resp = om
        .chat(
            ollama_runtime::ModelRole::Vision,
            model_override.as_deref(),
            vec![ollama_runtime::OllamaChatMessage {
                role: "user".to_string(),
                content: prompt,
                images: vec![data_url],
            }],
            0.1,
            None,
            None,
        )
        .await;
    Ok(resp)
}

#[tauri::command]
async fn ollama_chat_local(
    state: tauri::State<'_, AppState>,
    messages: Vec<ollama_runtime::OllamaChatMessage>,
    model_override: Option<String>,
    temperature: Option<f32>,
) -> Result<ollama_runtime::OllamaChatResponse, String> {
    let om = get_ollama_manager(&state);
    Ok(om
        .chat(
            ollama_runtime::ModelRole::Reasoning,
            model_override.as_deref(),
            messages,
            temperature.unwrap_or(0.2),
            None,
            None,
        )
        .await)
}

#[tauri::command]
fn vision_get_unified_observation(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    monitor_id: Option<String>,
    include_screenshot: Option<bool>,
) -> Result<computer_use_agent::UnifiedObservation, String> {
    computer_use_agent::capture_unified_observation(
        Some(&app),
        &state.vision,
        monitor_id.as_deref(),
        include_screenshot.unwrap_or(true),
    )
}

#[tauri::command]
fn vision_discover_apps() -> Vec<computer_use_agent::DiscoveredApp> {
    computer_use_agent::discover_installed_apps()
}

#[tauri::command]
async fn vision_start_autonomous_task(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    goal: String,
    conversation_id: Option<String>,
    dry_run: Option<bool>,
    limits: Option<computer_use_agent::TaskLimits>,
) -> Result<computer_use_agent::ComputerUseTaskRecord, String> {
    let cu = get_computer_use_manager(&state);
    let om = get_ollama_manager(&state);
    let j = get_jarvis_manager(&state);
    let cid = conversation_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| j.snapshot().conversation_id);
    cu.run_task(
        Some(app),
        &state.vision,
        &om,
        Some(&j),
        goal,
        cid,
        limits.unwrap_or_default(),
        dry_run.unwrap_or(false),
    )
    .await
}

#[tauri::command]
fn vision_pause_task(state: tauri::State<'_, AppState>) -> bool {
    state.vision.runtime.take_control("User paused autonomous task");
    get_computer_use_manager(&state).pause_active()
}

#[tauri::command]
fn vision_resume_task(state: tauri::State<'_, AppState>) -> bool {
    let _ = state.vision.runtime.resume("alpha_desktop_user");
    get_computer_use_manager(&state).resume_active()
}

#[tauri::command]
fn vision_cancel_task(state: tauri::State<'_, AppState>) -> bool {
    state.vision.runtime.emergency_stop("alpha_desktop_user", "Cancelled autonomous task");
    get_computer_use_manager(&state).cancel_active()
}

#[tauri::command]
fn vision_approve_step(
    state: tauri::State<'_, AppState>,
    approval_id: String,
    approved: bool,
) -> Result<(), String> {
    get_computer_use_manager(&state).resolve_approval(&approval_id, approved)
}

#[tauri::command]
fn vision_get_task_history(
    state: tauri::State<'_, AppState>,
) -> Vec<computer_use_agent::ComputerUseTaskRecord> {
    get_computer_use_manager(&state).history()
}

fn get_jarvis_manager(state: &AppState) -> Arc<jarvis_session::JarvisManager> {
    let mut guard = state.jarvis.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        return Arc::clone(existing);
    }
    let created = Arc::new(jarvis_session::JarvisManager::new(alpha_home()));
    *guard = Some(Arc::clone(&created));
    created
}

fn persist_jarvis_turn(
    state: &AppState,
    app: &tauri::AppHandle,
    conversation_id: &str,
    role: &str,
    content: &str,
    provider_id: Option<&str>,
    model_id: Option<&str>,
    status: &str,
) {
    // Stored strictly in Alpha Vision's own memory.json — decoupled from Alpha Code chat SQLite.
    let _ = state.vision_orchestrator.memory.append_message(
        conversation_id,
        role,
        content,
        "text",
        provider_id,
        model_id,
        None,
        status,
        None,
    );
    vision_orchestrator::VisionOrchestrator::emit_event(
        Some(app),
        conversation_id,
        "",
        "vision.memory.updated",
        json!({ "session_id": conversation_id }),
    );
}

fn try_speak_jarvis(
    vm: &voice_engine::VoiceManager,
    app: &tauri::AppHandle,
    jarvis: &jarvis_session::JarvisManager,
    turn_gen: u64,
    text: &str,
    want_speak: bool,
) -> (bool, Option<String>) {
    if !want_speak {
        return (false, None);
    }
    if !jarvis.is_current_turn(turn_gen) {
        return (false, None);
    }
    match vm.speak_with_events(text, Some(app.clone())) {
        Ok(started) => {
            if started {
                let _ = jarvis.update_assistant_subtitle(turn_gen, text, 0, 1, true, Some(app));
            }
            (started, None)
        }
        Err(e) => {
            log_event("WARN", &format!("Jarvis TTS failed: {}", redact_secrets(&e)));
            (false, Some(e))
        }
    }
}

#[tauri::command]
fn jarvis_get_state(state: tauri::State<'_, AppState>) -> jarvis_session::JarvisSnapshot {
    get_jarvis_manager(&state).snapshot()
}

#[tauri::command]
fn get_orchestration_config() -> orchestration_config::OrchestrationConfig {
    orchestration_config::load_orchestration_config(&alpha_home())
}

#[tauri::command]
fn save_orchestration_config(
    config: orchestration_config::OrchestrationConfig,
) -> Result<orchestration_config::OrchestrationConfig, String> {
    orchestration_config::save_orchestration_config(&alpha_home(), &config)
}

#[tauri::command]
fn toggle_favorite_model(
    provider_id: String,
    model_id: String,
) -> Result<orchestration_config::OrchestrationConfig, String> {
    orchestration_config::toggle_favorite(&alpha_home(), &provider_id, &model_id)
}

#[tauri::command]
fn record_recent_model(
    provider_id: String,
    model_id: String,
) -> Result<orchestration_config::OrchestrationConfig, String> {
    orchestration_config::record_recent(&alpha_home(), &provider_id, &model_id)
}

#[tauri::command]
fn set_conversation_model(
    conversation_id: String,
    provider_id: String,
    model_id: String,
    orchestrator_provider_id: Option<String>,
    orchestrator_model_id: Option<String>,
) -> Result<orchestration_config::OrchestrationConfig, String> {
    orchestration_config::bind_conversation_model(
        &alpha_home(),
        &conversation_id,
        orchestration_config::ConversationModelBinding {
            provider_id,
            model_id,
            orchestrator_provider_id,
            orchestrator_model_id,
        },
    )
}

#[tauri::command]
fn jarvis_set_vision_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    provider_id: Option<String>,
    model_id: Option<String>,
) -> jarvis_session::JarvisSnapshot {
    get_jarvis_manager(&state).set_vision_model(provider_id, model_id, Some(&app))
}

#[tauri::command]
fn jarvis_set_reasoning_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    provider_id: Option<String>,
    model_id: Option<String>,
) -> jarvis_session::JarvisSnapshot {
    get_jarvis_manager(&state).set_reasoning_model(provider_id, model_id, Some(&app))
}

#[tauri::command]
fn jarvis_set_modality(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    modality: String,
) -> jarvis_session::JarvisSnapshot {
    let parsed = jarvis_session::ResponseModality::parse(&modality);
    get_jarvis_manager(&state).set_response_modality(parsed, Some(&app))
}

#[tauri::command]
fn jarvis_set_session_mode(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    mode: String,
) -> jarvis_session::JarvisSnapshot {
    let parsed = jarvis_session::JarvisSessionMode::parse(&mode);
    let vm = get_voice_manager(&state);
    if parsed == jarvis_session::JarvisSessionMode::Idle {
        vm.cancel_recording();
    }
    get_jarvis_manager(&state).set_session_mode(parsed, Some(&app))
}

#[tauri::command]
fn jarvis_new_conversation(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<jarvis_session::JarvisSnapshot, String> {
    // Creates a fresh independent Alpha Vision session without touching Alpha Code chat SQLite.
    let sid = state.vision_orchestrator.new_session(Some(&app));
    let vm = get_voice_manager(&state);
    vm.stop_speaking();
    let snap = get_jarvis_manager(&state).set_conversation_id(sid, true, Some(&app));
    Ok(snap)
}

#[tauri::command]
fn jarvis_set_conversation(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> jarvis_session::JarvisSnapshot {
    let clean = conversation_id.trim().to_string();
    if clean.is_empty() {
        return get_jarvis_manager(&state).snapshot();
    }
    state.vision_orchestrator.set_active_session(&clean);
    get_jarvis_manager(&state).set_conversation_id(clean, true, Some(&app))
}

#[tauri::command]
fn jarvis_set_partial_subtitle(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    text: String,
    is_final: bool,
) -> jarvis_session::JarvisSnapshot {
    let j = get_jarvis_manager(&state);
    let _ = j.set_state(
        if is_final {
            jarvis_session::JarvisState::Transcribing
        } else {
            jarvis_session::JarvisState::Listening
        },
        None,
        None,
        Some(&app),
    );
    j.update_user_subtitle(&text, is_final, Some(&app))
}

#[tauri::command]
async fn jarvis_interrupt(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    reason: Option<String>,
) -> Result<jarvis_session::JarvisSnapshot, String> {
    let why = reason
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Interrupted by user".to_string());
    let vm = get_voice_manager(&state);
    vm.cancel_recording();
    vm.stop_speaking();
    state.vision.runtime.emergency_stop("jarvis_interrupt", &why);
    let _ = get_computer_use_manager(&state).cancel_active();
    let _ = state.vision_orchestrator.cancel_active(Some(&app));
    state
        .vision
        .esc_active
        .store(false, std::sync::atomic::Ordering::Relaxed);
    // Isolation boundary: interrupting Alpha Vision NEVER cancels active Alpha Code chat executions.
    vision_bridge::emit_vision_event(&app, "emergency_stop", json!({ "reason": why }));
    Ok(get_jarvis_manager(&state).interrupt(&why, Some(&app)))
}

#[tauri::command]
async fn jarvis_respond_approval(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    approval_id: String,
    approved: bool,
) -> Result<jarvis_session::JarvisSnapshot, String> {
    let j = get_jarvis_manager(&state);
    let pending = j
        .snapshot()
        .pending_approval
        .ok_or_else(|| "No pending approval request.".to_string())?;
    if pending.id != approval_id {
        return Err("Approval request is stale or already resolved.".to_string());
    }
    j.set_pending_approval(None, Some(&app));
    if !approved {
        if pending.ticket_id.is_some() {
            state
                .vision
                .runtime
                .deny_pending_confirmation("physical_user");
        }
        let msg = format!("Cancelled: {}", pending.title);
        persist_jarvis_turn(
            &state,
            &app,
            &j.snapshot().conversation_id,
            "assistant",
            &msg,
            None,
            None,
            "CANCELLED",
        );
        let snap = j.set_state(
            jarvis_session::JarvisState::Idle,
            Some(Some(msg.clone())),
            None,
            Some(&app),
        );
        let _ = j.update_assistant_subtitle(snap.turn_generation, &msg, 0, 1, false, Some(&app));
        return Ok(j.snapshot());
    }

    if let Some(task_id) = pending.task_id {
        let _ = j.set_state(
            jarvis_session::JarvisState::Executing,
            Some(Some(pending.title.clone())),
            None,
            Some(&app),
        );
        let res = vision_bridge::approve_plan_impl(&app, &state.vision, &task_id, None)?;
        persist_jarvis_turn(
            &state,
            &app,
            &j.snapshot().conversation_id,
            "assistant",
            &res.summary,
            None,
            None,
            "COMPLETED",
        );
        let snap = j.set_state(
            jarvis_session::JarvisState::Completed,
            Some(Some(res.summary.clone())),
            None,
            Some(&app),
        );
        let _ = j.update_assistant_subtitle(snap.turn_generation, &res.summary, 0, 1, false, Some(&app));
        return Ok(j.snapshot());
    }

    if let Some(ticket_id) = pending.ticket_id {
        let _ = state
            .vision
            .runtime
            .confirm_pending_physically(ticket_id, true)
            .map_err(|e| e.to_string())?;
        return Ok(j.set_state(
            jarvis_session::JarvisState::Completed,
            Some(Some(format!("Approved: {}", pending.title))),
            None,
            Some(&app),
        ));
    }

    // Approved high-impact Alpha Vision request: execute inside Vision's own runtime (zero chat coupling).
    let conv_id = j.snapshot().conversation_id;
    let prefs = jarvis_session::load_prefs(&alpha_home());
    let entries = registry_with_prefs();
    let _ = j.set_state(
        jarvis_session::JarvisState::Executing,
        Some(Some(pending.title.clone())),
        None,
        Some(&app),
    );
    let reply = state
        .vision_orchestrator
        .run_reasoning_task(
            Some(&app),
            &state.vision.runtime,
            &legacy_secrets_path(),
            &prefs,
            &entries,
            &conv_id,
            &pending.original_input,
            &pending.input_modality,
            None,
            None,
            None,
            true,
        )
        .await;
    let snap = j.set_state(
        if reply.ok {
            jarvis_session::JarvisState::Completed
        } else if reply.cancelled {
            jarvis_session::JarvisState::Interrupted
        } else {
            jarvis_session::JarvisState::Error
        },
        Some(Some(reply.assistant_text.chars().take(80).collect())),
        reply.error.map(Some),
        Some(&app),
    );
    let _ = j.update_assistant_subtitle(
        snap.turn_generation,
        &reply.assistant_text,
        0,
        1,
        false,
        Some(&app),
    );
    Ok(j.snapshot())
}

#[derive(Clone, Debug, serde::Deserialize)]
struct JarvisSubmitInput {
    pub text: String,
    pub input_modality: String, // "voice" | "text"
    pub conversation_id: Option<String>,
    pub project_id: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    #[serde(default)]
    pub attachments: Vec<String>,
}

#[tauri::command]
async fn jarvis_submit_input(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    input: JarvisSubmitInput,
) -> Result<jarvis_session::JarvisInputReply, String> {
    let clean = input.text.trim().to_string();
    if clean.is_empty() {
        return Err("Message cannot be empty.".to_string());
    }
    let modality = if input.input_modality.eq_ignore_ascii_case("voice") {
        "voice"
    } else {
        "text"
    };
    let fg_title = state.vision.runtime.foreground_window().map(|w| w.title);
    if modality == "voice" {
        if let Some(ref title) = fg_title {
            if voice_intent::contains_password_or_secret_context(title) {
                return Err(
                    "Blocked voice command while a sensitive password or payment window is focused."
                        .to_string(),
                );
            }
        }
    }

    let j = get_jarvis_manager(&state);
    let vm = get_voice_manager(&state);
    // Stop any previous speech immediately on new user input (barge-in priority).
    vm.stop_speaking();

    if let Some(ref cid) = input.conversation_id {
        if !cid.trim().is_empty() {
            j.set_conversation_id(cid.trim().to_string(), false, Some(&app));
        }
    }

    let conv_id = j.snapshot().conversation_id;
    let want_speak = j.snapshot().response_modality.should_speak(modality);
    let (turn_gen, _snap0) = j.begin_turn(&clean, modality, fg_title.clone(), Some(&app));
    let intent = voice_intent::classify_voice_intent(&clean);

    // 1. Immediate cancellation / silence / session controls
    match intent.action.as_str() {
        "interrupt_all" => {
            vm.cancel_recording();
            vm.stop_speaking();
            state
                .vision
                .runtime
                .emergency_stop("jarvis_user", "User stop command");
            let _ = get_computer_use_manager(&state).cancel_active();
            let fired = state.vision_orchestrator.cancel_active(Some(&app));
            let reply = if fired {
                "Stopped Alpha Vision task.".to_string()
            } else {
                "Stopped.".to_string()
            };
            persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
            persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "CANCELLED");
            let _ = j.interrupt(&reply, Some(&app));
            let _ = j.update_assistant_subtitle(j.snapshot().turn_generation, &reply, 0, 1, false, Some(&app));
            let (spoken, speech_error) =
                try_speak_jarvis(&vm, &app, &j, j.snapshot().turn_generation, &reply, want_speak);
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: j.snapshot().turn_generation,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken,
                assistant_text: Some(reply),
                speech_error,
                snapshot: j.snapshot(),
            });
        }
        "stop_speaking" => {
            vm.stop_speaking();
            let reply = "Okay, I'll stay quiet.".to_string();
            let snap = j.set_state(jarvis_session::JarvisState::Idle, Some(Some(reply.clone())), None, Some(&app));
            let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: snap.turn_generation,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken: false,
                assistant_text: Some(reply),
                speech_error: None,
                snapshot: snap,
            });
        }
        "end_session" => {
            vm.cancel_recording();
            vm.stop_speaking();
            let _ = j.set_session_mode(jarvis_session::JarvisSessionMode::Idle, Some(&app));
            let reply = "Voice session ended. I'm here whenever you need me.".to_string();
            let snap = j.set_state(jarvis_session::JarvisState::Idle, Some(Some(reply.clone())), None, Some(&app));
            let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: snap.turn_generation,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken: false,
                assistant_text: Some(reply),
                speech_error: None,
                snapshot: snap,
            });
        }
        "pause" => {
            state.vision.runtime.take_control("User pause command");
            let _ = get_computer_use_manager(&state).pause_active();
            let reply = "Paused. You have control.".to_string();
            persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
            persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "COMPLETED");
            let _ = j.set_state(jarvis_session::JarvisState::Idle, Some(Some(reply.clone())), None, Some(&app));
            let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
            let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak);
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: turn_gen,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken,
                assistant_text: Some(reply),
                speech_error,
                snapshot: j.snapshot(),
            });
        }
        "resume" => {
            let _ = state.vision.runtime.resume("jarvis_user");
            let _ = get_computer_use_manager(&state).resume_active();
            let reply = "Resumed.".to_string();
            persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
            persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "COMPLETED");
            let _ = j.set_state(jarvis_session::JarvisState::Idle, Some(Some(reply.clone())), None, Some(&app));
            let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
            let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak);
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: turn_gen,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken,
                assistant_text: Some(reply),
                speech_error,
                snapshot: j.snapshot(),
            });
        }
        "repeat_last" => {
            let last = vm
                .last_spoken()
                .unwrap_or_else(|| "Nothing spoken yet in this session.".to_string());
            let _ = j.update_assistant_subtitle(turn_gen, &last, 0, 1, false, Some(&app));
            let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &last, true);
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: turn_gen,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken,
                assistant_text: Some(last),
                speech_error,
                snapshot: j.snapshot(),
            });
        }
        "adjust_speech_rate" => {
            let delta = intent.speech_rate_delta.unwrap_or(0.0);
            let updated = vm.adjust_speech_rate(delta)?;
            let reply = format!("Speech speed set to {:.1}x.", updated.speech_rate);
            let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
            let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak);
            let _ = j.set_state(
                if spoken {
                    jarvis_session::JarvisState::Speaking
                } else {
                    jarvis_session::JarvisState::Completed
                },
                Some(Some(reply.clone())),
                None,
                Some(&app),
            );
            return Ok(jarvis_session::JarvisInputReply {
                ok: true,
                turn_generation: turn_gen,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken,
                assistant_text: Some(reply),
                speech_error,
                snapshot: j.snapshot(),
            });
        }
        _ => {}
    }

    // 2. Safety gate for destructive or sensitive requests — NEVER auto-execute!
    if let Some(reason) = voice_intent::is_destructive_request(&clean)
        .or_else(|| intent.requires_confirmation.then_some("This action requires explicit confirmation."))
    {
        persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
        let approval = jarvis_session::JarvisPendingApproval {
            id: format!("appr-{}", Uuid::new_v4().simple()),
            kind: "destructive_request".to_string(),
            title: clean.chars().take(72).collect(),
            reason: reason.to_string(),
            original_input: clean.clone(),
            input_modality: modality.to_string(),
            task_id: None,
            ticket_id: None,
            created_at_ms: chrono::Utc::now().timestamp_millis(),
        };
        let reply = format!("Please confirm before I continue: {reason}");
        persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "COMPLETED");
        j.set_pending_approval(Some(approval), Some(&app));
        let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
        let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak);
        return Ok(jarvis_session::JarvisInputReply {
            ok: true,
            turn_generation: turn_gen,
            conversation_id: conv_id,
            handled_locally: true,
            execution_id: None,
            spoken,
            assistant_text: Some(reply),
            speech_error,
            snapshot: j.snapshot(),
        });
    }

    // 3. Safe allowlisted app launch & verification
    if intent.action == "open_app" {
        if let Some(ref target_name) = intent.target_app {
            if let Some((display, program)) = voice_intent::resolve_safe_app_launch(target_name) {
                let _ = j.set_state(
                    jarvis_session::JarvisState::Executing,
                    Some(Some(format!("Opening {display}"))),
                    None,
                    Some(&app),
                );
                let mut cmd = Command::new(program);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                match cmd.spawn() {
                    Ok(_) => {
                        let _ = j.set_state(
                            jarvis_session::JarvisState::Verifying,
                            Some(Some(format!("Checking {display}"))),
                            None,
                            Some(&app),
                        );
                        tokio::time::sleep(Duration::from_millis(650)).await;
                        let wins = vision_bridge::list_windows_impl(&state.vision).unwrap_or_default();
                        let key = display.split_whitespace().next().unwrap_or(display).to_ascii_lowercase();
                        let verified = wins.iter().any(|w| w.title.to_ascii_lowercase().contains(&key));
                        j.set_context_observation(None, fg_title, Some(display.to_string()), Some(&app));
                        let reply = if verified {
                            format!("Opened {display}.")
                        } else {
                            format!("Launched {display}. Its window may still be starting.")
                        };
                        persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
                        persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "COMPLETED");
                        let _ = j.set_state(
                            jarvis_session::JarvisState::Completed,
                            Some(Some(reply.clone())),
                            None,
                            Some(&app),
                        );
                        let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
                        let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak);
                        return Ok(jarvis_session::JarvisInputReply {
                            ok: true,
                            turn_generation: turn_gen,
                            conversation_id: conv_id,
                            handled_locally: true,
                            execution_id: None,
                            spoken,
                            assistant_text: Some(reply),
                            speech_error,
                            snapshot: j.snapshot(),
                        });
                    }
                    Err(e) => {
                        let reply = format!("Could not launch {display}: {e}");
                        persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
                        persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "FAILED");
                        let _ = j.set_state(
                            jarvis_session::JarvisState::Error,
                            Some(Some(reply.clone())),
                            Some(Some(reply.clone())),
                            Some(&app),
                        );
                        return Ok(jarvis_session::JarvisInputReply {
                            ok: false,
                            turn_generation: turn_gen,
                            conversation_id: conv_id,
                            handled_locally: true,
                            execution_id: None,
                            spoken: false,
                            assistant_text: Some(reply),
                            speech_error: None,
                            snapshot: j.snapshot(),
                        });
                    }
                }
            }
        }
    }

    // 3b. Safe window state commands (maximize / minimize / restore active external window)
    if matches!(intent.action.as_str(), "window_maximize" | "window_minimize" | "window_restore") {
        let wins = vision_bridge::list_windows_impl(&state.vision).unwrap_or_default();
        if let Some(target_win) = wins.iter().find(|w| w.is_foreground).or_else(|| wins.first()) {
            let op = match intent.action.as_str() {
                "window_maximize" => alpha_vision::computer_use::WindowOperation::Maximize,
                "window_minimize" => alpha_vision::computer_use::WindowOperation::Minimize,
                _ => alpha_vision::computer_use::WindowOperation::Restore,
            };
            let op_label = match intent.action.as_str() {
                "window_maximize" => "Maximized",
                "window_minimize" => "Minimized",
                _ => "Restored",
            };
            let act = alpha_vision::computer_use::ExtendedDesktopAction::WindowManage {
                window_id: target_win.id,
                operation: op,
            };
            let res = vision_bridge::run_mode_impl(
                &app,
                &state.vision,
                "act",
                clean.clone(),
                Some("primary".to_string()),
                Some(target_win.title.clone()),
                Some(vec![act]),
            );
            let (ok, reply) = match res {
                Ok(r) if r.status == "needs_approval" => {
                    let approval = jarvis_session::JarvisPendingApproval {
                        id: format!("appr-{}", Uuid::new_v4().simple()),
                        kind: "dry_run_plan".to_string(),
                        title: format!("{op_label} {}", target_win.title),
                        reason: r.summary.clone(),
                        original_input: clean.clone(),
                        input_modality: modality.to_string(),
                        task_id: Some(r.task_id),
                        ticket_id: None,
                        created_at_ms: chrono::Utc::now().timestamp_millis(),
                    };
                    j.set_pending_approval(Some(approval), Some(&app));
                    (true, r.summary)
                }
                Ok(r) if r.error.is_none() => (true, format!("{op_label} {}.", target_win.title)),
                Ok(r) => (false, r.error.unwrap_or(r.summary)),
                Err(e) => (false, e),
            };
            persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
            persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, if ok { "COMPLETED" } else { "FAILED" });
            let _ = j.set_state(
                if j.snapshot().pending_approval.is_some() {
                    jarvis_session::JarvisState::WaitingForApproval
                } else if ok {
                    jarvis_session::JarvisState::Completed
                } else {
                    jarvis_session::JarvisState::Error
                },
                Some(Some(reply.clone())),
                if ok { None } else { Some(Some(reply.clone())) },
                Some(&app),
            );
            let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
            let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak && ok);
            return Ok(jarvis_session::JarvisInputReply {
                ok,
                turn_generation: turn_gen,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken,
                assistant_text: Some(reply),
                speech_error,
                snapshot: j.snapshot(),
            });
        }
    }

    // 4. Screen observation questions (read-only Guide via TempMainCaptureGuard + real window/vision check)
    if intent.action == "vision_guide" {
        let _ = j.set_state(
            jarvis_session::JarvisState::Observing,
            Some(Some("Looking at your screen…".to_string())),
            None,
            Some(&app),
        );
        let cap_opt = {
            let _guard = vision_bridge::TempMainCaptureGuard::enter(&app, &state.vision);
            vision_bridge::capture_gated_impl(&state.vision, Some("primary"), true).ok()
        };
        let wins = vision_bridge::list_windows_impl(&state.vision).unwrap_or_default();
        if let Some(ref cap) = cap_opt {
            j.set_context_observation(Some(cap.frame_id), cap.active_window_title.clone(), None, Some(&app));
        }

        // Resolve ALPHA VISION model strictly from Jarvis prefs (isolated from chat/orchestrator config).
        let entries = registry_with_prefs();
        let j_snap = j.snapshot();
        let explicit_vision_pid = j_snap
            .vision_provider_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let chosen_entry = if let Some(vpid) = explicit_vision_pid {
            entries.iter().find(|e| e.id == vpid && (e.configured || e.local))
        } else {
            entries
                .iter()
                .find(|e| (e.configured || e.local) && e.capabilities.vision)
        };

        let reply = if let Some(vpid) = explicit_vision_pid {
            if let Some(entry) = chosen_entry {
                let mid = j_snap
                    .vision_model_id
                    .clone()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| {
                        entry
                            .selected_model
                            .clone()
                            .unwrap_or_else(|| entry.default_model.clone())
                    });
                if !vision_bridge::check_vision_model_support(entry, &mid) {
                    format!(
                        "Selected ALPHA VISION model '{}/{}' does not support vision/image inputs. Pick a vision-capable model in ALPHA VISION's model selector.",
                        entry.name, mid
                    )
                } else {
                    let _ = j.set_state(
                        jarvis_session::JarvisState::Thinking,
                        Some(Some("Analyzing screen…".to_string())),
                        None,
                        Some(&app),
                    );
                    let analysis = vision_bridge::analyze_screen_impl(
                        &app,
                        &state.vision,
                        &alpha_home(),
                        &legacy_secrets_path(),
                        entry,
                        &mid,
                        &clean,
                        Some("primary"),
                        cap_opt.as_ref().map(|c| c.frame_id),
                        &entries,
                    )
                    .await;
                    if analysis.ok {
                        analysis
                            .analysis
                            .unwrap_or_else(|| "Screen analyzed with no text returned.".to_string())
                    } else {
                        let win_summary = if wins.is_empty() {
                            "No other visible windows detected.".to_string()
                        } else {
                            let names: Vec<String> =
                                wins.iter().take(5).map(|w| w.title.clone()).collect();
                            format!("Open windows: {}.", names.join(", "))
                        };
                        format!(
                            "{} ({})",
                            analysis
                                .error
                                .unwrap_or_else(|| "Vision analysis unavailable.".to_string()),
                            win_summary
                        )
                    }
                }
            } else {
                format!(
                    "ALPHA VISION provider '{vpid}' is not currently configured or reachable. Choose another vision-capable model in ALPHA VISION."
                )
            }
        } else if let Some(entry) = chosen_entry {
            let mid = entry
                .selected_model
                .clone()
                .unwrap_or_else(|| entry.default_model.clone());
            let _ = j.set_state(
                jarvis_session::JarvisState::Thinking,
                Some(Some("Analyzing screen…".to_string())),
                None,
                Some(&app),
            );
            let analysis = vision_bridge::analyze_screen_impl(
                &app,
                &state.vision,
                &alpha_home(),
                &legacy_secrets_path(),
                entry,
                &mid,
                &clean,
                Some("primary"),
                cap_opt.as_ref().map(|c| c.frame_id),
                &entries,
            )
            .await;
            if analysis.ok {
                analysis
                    .analysis
                    .unwrap_or_else(|| "Screen analyzed with no text returned.".to_string())
            } else {
                let win_summary = if wins.is_empty() {
                    "No other visible windows detected.".to_string()
                } else {
                    let names: Vec<String> = wins.iter().take(5).map(|w| w.title.clone()).collect();
                    format!("Open windows: {}.", names.join(", "))
                };
                format!(
                    "{} ({})",
                    analysis
                        .error
                        .unwrap_or_else(|| "Vision analysis unavailable.".to_string()),
                    win_summary
                )
            }
        } else {
            let names: Vec<String> = wins.iter().take(6).map(|w| w.title.clone()).collect();
            if names.is_empty() {
                "Screen captured. No other visible desktop windows were detected, and no vision-capable model is selected for visual reasoning.".to_string()
            } else {
                format!(
                    "I captured your screen. Visible windows: {}. Select a vision-capable model in ALPHA VISION to analyze screenshots in detail.",
                    names.join(", ")
                )
            }
        };

        if !j.is_current_turn(turn_gen) {
            return Ok(jarvis_session::JarvisInputReply {
                ok: false,
                turn_generation: turn_gen,
                conversation_id: conv_id,
                handled_locally: true,
                execution_id: None,
                spoken: false,
                assistant_text: None,
                speech_error: None,
                snapshot: j.snapshot(),
            });
        }
        persist_jarvis_turn(&state, &app, &conv_id, "user", &clean, None, None, "COMPLETED");
        persist_jarvis_turn(&state, &app, &conv_id, "assistant", &reply, None, None, "COMPLETED");
        let _ = j.set_state(
            jarvis_session::JarvisState::Completed,
            Some(Some(reply.chars().take(80).collect())),
            None,
            Some(&app),
        );
        let _ = j.update_assistant_subtitle(turn_gen, &reply, 0, 1, false, Some(&app));
        let (spoken, speech_error) = try_speak_jarvis(&vm, &app, &j, turn_gen, &reply, want_speak);
        return Ok(jarvis_session::JarvisInputReply {
            ok: true,
            turn_generation: turn_gen,
            conversation_id: conv_id,
            handled_locally: true,
            execution_id: None,
            spoken,
            assistant_text: Some(reply),
            speech_error,
            snapshot: j.snapshot(),
        });
    }

    // 5. Independent Alpha Vision reasoning, planning & desktop execution.
    // ZERO dependency on Alpha Code's ExecutionManager, daemon_session, or chat SQLite.
    let _ = j.set_state(
        jarvis_session::JarvisState::Thinking,
        Some(Some(clean.chars().take(80).collect())),
        None,
        Some(&app),
    );
    let orch = Arc::clone(&state.vision_orchestrator);
    let runtime = Arc::clone(&state.vision.runtime);
    let j_bg = Arc::clone(&j);
    let vm_bg = Arc::clone(&vm);
    let app_bg = app.clone();
    let secrets_path = legacy_secrets_path();
    let prefs = jarvis_session::load_prefs(&alpha_home());
    let entries = registry_with_prefs();
    let cid_bg = conv_id.clone();
    let mut prompt_bg = clean.clone();
    if !input.attachments.is_empty() {
        let valid_paths: Vec<String> = input
            .attachments
            .iter()
            .filter_map(|p| validate_attachment_path(p).ok().map(|meta| meta.path))
            .collect();
        if !valid_paths.is_empty() {
            prompt_bg.push_str(&format!("\n\nAttached files:\n{}", valid_paths.join("\n")));
        }
    }
    let modality_bg = modality.to_string();
    let ov_pid = input.provider_id.clone();
    let ov_mid = input.model_id.clone();
    let cwd_bg = input
        .project_id
        .as_deref()
        .and_then(|pid| find_project(pid).ok().map(|p| p.path));
    let synthetic_task_id = format!("vt-{}", &Uuid::new_v4().simple().to_string()[..10]);
    let _ = j.set_execution_link(turn_gen, Some(synthetic_task_id.clone()), Some(&app));

    tauri::async_runtime::spawn(async move {
        let effective_provider_id = ov_pid
            .clone()
            .or_else(|| prefs.vision_provider_id.clone())
            .or_else(|| prefs.reasoning_provider_id.clone());
        let effective_model_id = ov_mid
            .clone()
            .or_else(|| prefs.vision_model_id.clone())
            .or_else(|| prefs.reasoning_model_id.clone());

        let reply = if vision_cli_runner::is_cli_provider_id(effective_provider_id.as_deref()) {
            let pid = effective_provider_id
                .as_deref()
                .unwrap_or("cli:antigravity");
            vision_cli_runner::run_cli_vision_task(
                Some(&app_bg),
                &orch,
                &j_bg,
                turn_gen,
                &cid_bg,
                pid,
                effective_model_id.as_deref(),
                &prompt_bg,
                &modality_bg,
                cwd_bg.as_deref(),
            )
            .await
        } else {
            orch.run_reasoning_task(
                Some(&app_bg),
                &runtime,
                &secrets_path,
                &prefs,
                &entries,
                &cid_bg,
                &prompt_bg,
                &modality_bg,
                ov_pid.as_deref(),
                ov_mid.as_deref(),
                cwd_bg.as_deref(),
                false,
            )
            .await
        };
        if !j_bg.is_current_turn(turn_gen) {
            return;
        }
        let _ = j_bg.set_execution_link(turn_gen, None, Some(&app_bg));
        if let Some((_tool_name, title, reason, _args)) = reply.requires_approval {
            let approval = jarvis_session::JarvisPendingApproval {
                id: format!("appr-{}", Uuid::new_v4().simple()),
                kind: "destructive_request".to_string(),
                title,
                reason,
                original_input: prompt_bg,
                input_modality: modality_bg,
                task_id: None,
                ticket_id: None,
                created_at_ms: chrono::Utc::now().timestamp_millis(),
            };
            j_bg.set_pending_approval(Some(approval), Some(&app_bg));
            return;
        }
        if reply.cancelled {
            let _ = j_bg.set_state(
                jarvis_session::JarvisState::Interrupted,
                Some(Some("Cancelled".to_string())),
                None,
                Some(&app_bg),
            );
            return;
        }
        if let Some(err) = reply.error {
            let _ = j_bg.set_state(
                jarvis_session::JarvisState::Error,
                Some(Some("Task failed".to_string())),
                Some(Some(err.clone())),
                Some(&app_bg),
            );
            let _ = j_bg.update_assistant_subtitle(turn_gen, &err, 0, 1, false, Some(&app_bg));
            return;
        }
        let subtitle = if reply.assistant_text.trim().is_empty() {
            "Done.".to_string()
        } else {
            reply.assistant_text.clone()
        };
        let _ = j_bg.update_assistant_subtitle(turn_gen, &subtitle, 0, 1, false, Some(&app_bg));
        let (spoken, _) = try_speak_jarvis(&vm_bg, &app_bg, &j_bg, turn_gen, &subtitle, want_speak);
        if !spoken {
            let _ = j_bg.set_state(
                jarvis_session::JarvisState::Completed,
                Some(None),
                None,
                Some(&app_bg),
            );
        }
    });

    Ok(jarvis_session::JarvisInputReply {
        ok: true,
        turn_generation: turn_gen,
        conversation_id: conv_id,
        handled_locally: false,
        execution_id: Some(synthetic_task_id),
        spoken: false,
        assistant_text: None,
        speech_error: None,
        snapshot: j.snapshot(),
    })
}

fn get_voice_manager(state: &AppState) -> Arc<voice_engine::VoiceManager> {
    let mut guard = state.voice.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        return Arc::clone(existing);
    }
    let created = Arc::new(voice_engine::VoiceManager::new(alpha_home()));
    *guard = Some(Arc::clone(&created));
    created
}

#[derive(Clone, Debug, serde::Serialize)]
struct VoiceCommandOutcome {
    pub intent: voice_intent::VoiceIntentResult,
    pub handled: bool,
    pub routed_to: String,
    pub message: String,
    pub spoken_feedback: Option<String>,
    pub navigate_to: Option<String>,
    pub prompt_to_dispatch: Option<String>,
    pub vision_mode: Option<String>,
    pub cancelled_executions: usize,
}

#[tauri::command]
fn voice_get_status(state: tauri::State<'_, AppState>) -> voice_engine::VoiceStatus {
    get_voice_manager(&state).status()
}

#[tauri::command]
fn voice_get_settings(state: tauri::State<'_, AppState>) -> voice_engine::VoiceSettings {
    get_voice_manager(&state).settings()
}

#[tauri::command]
fn voice_save_settings(
    state: tauri::State<'_, AppState>,
    settings: voice_engine::VoiceSettings,
) -> Result<voice_engine::VoiceSettings, String> {
    get_voice_manager(&state).update_settings(settings)
}

#[tauri::command]
fn voice_list_devices() -> Vec<voice_engine::VoiceDeviceInfo> {
    voice_engine::list_input_devices()
}

#[tauri::command]
fn voice_list_voices() -> Vec<voice_engine::VoiceTtsVoice> {
    voice_engine::list_installed_tts_voices()
}

#[tauri::command]
fn voice_start_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<voice_engine::VoiceStatus, String> {
    let vm = get_voice_manager(&state);
    vm.start_recording(Some(app))?;
    Ok(vm.status())
}

#[tauri::command]
fn start_mic(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<voice_engine::VoiceStatus, String> {
    let vm = get_voice_manager(&state);
    vm.start_mic(app)
}

#[tauri::command]
fn stop_mic(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> voice_engine::VoiceStatus {
    let vm = get_voice_manager(&state);
    vm.stop_mic(Some(app))
}

#[tauri::command]
async fn voice_stop_recording(
    state: tauri::State<'_, AppState>,
) -> Result<voice_engine::VoiceStopResult, String> {
    let vm = get_voice_manager(&state);
    vm.stop_recording_and_transcribe(false).await
}

#[tauri::command]
fn voice_cancel_recording(state: tauri::State<'_, AppState>) -> voice_engine::VoiceStatus {
    let vm = get_voice_manager(&state);
    vm.cancel_recording();
    vm.status()
}

#[tauri::command]
fn voice_speak(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    text: String,
) -> Result<bool, String> {
    get_voice_manager(&state).speak_with_events(&text, Some(app))
}

#[tauri::command]
fn voice_stop_speaking(state: tauri::State<'_, AppState>) -> voice_engine::VoiceStatus {
    let vm = get_voice_manager(&state);
    vm.stop_speaking();
    vm.status()
}

#[tauri::command]
fn voice_set_hands_free(
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<voice_engine::VoiceSettings, String> {
    get_voice_manager(&state).set_hands_free(enabled)
}

#[tauri::command]
fn voice_set_wake_word(
    state: tauri::State<'_, AppState>,
    enabled: bool,
    phrase: Option<String>,
) -> Result<voice_engine::VoiceSettings, String> {
    get_voice_manager(&state).set_wake_word(enabled, phrase)
}

#[tauri::command]
async fn voice_interrupt_all(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    let vm = get_voice_manager(&state);
    vm.cancel_recording();
    vm.stop_speaking();
    state
        .vision
        .runtime
        .emergency_stop("voice_interrupt", "Voice interruption emergency stop");
    state
        .vision
        .esc_active
        .store(false, std::sync::atomic::Ordering::Relaxed);
    vision_bridge::emit_vision_event(
        &app,
        "emergency_stop",
        json!({ "reason": "Voice interruption emergency stop" }),
    );
    let exec_mgr = state.execution_manager.lock().ok().and_then(|g| g.clone());
    let mut cancelled_count = 0usize;
    if let Some(mgr) = exec_mgr {
        let active_ids: Vec<String> = mgr
            .list_executions(None, 50)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|r| !r.status.is_terminal())
            .map(|r| r.id)
            .collect();
        for id in active_ids {
            if mgr.cancel_execution(&id).await.is_ok() {
                cancelled_count += 1;
            }
        }
    }
    Ok(json!({
        "ok": true,
        "cancelled_executions": cancelled_count,
        "voice": vm.status(),
        "vision_state": state.vision.runtime.status().safety.state,
    }))
}

#[tauri::command]
async fn voice_process_transcript(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    transcript: String,
    vision_mode: Option<String>,
    speak_reply: Option<bool>,
) -> Result<VoiceCommandOutcome, String> {
    let vm = get_voice_manager(&state);
    if let Some(fg) = state.vision.runtime.foreground_window() {
        if voice_intent::contains_password_or_secret_context(&fg.title) {
            return Err("Blocked voice command while a sensitive password or payment window is focused.".to_string());
        }
    }
    let cleaned = transcript.trim().to_string();
    if cleaned.is_empty() {
        return Err("Transcript is empty.".to_string());
    }
    voice_engine::emit_caption(&app, "user", &cleaned, true);
    let intent = voice_intent::classify_voice_intent(&cleaned);
    let want_speak = speak_reply.unwrap_or(false);

    let outcome = match intent.action.as_str() {
        "interrupt_all" => {
            vm.cancel_recording();
            vm.stop_speaking();
            state
                .vision
                .runtime
                .emergency_stop("voice_user", "Voice stop command");
            state
                .vision
                .esc_active
                .store(false, std::sync::atomic::Ordering::Relaxed);
            let _ = get_computer_use_manager(&state).cancel_active();
            let fired = state.vision_orchestrator.cancel_active(Some(&app));
            let cancelled = usize::from(fired);
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "interrupt".to_string(),
                message: "Stopped active voice and Alpha Vision desktop tasks.".to_string(),
                spoken_feedback: Some("Stopped.".to_string()),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: cancelled,
            }
        }
        "pause" => {
            state.vision.runtime.take_control("Voice pause command");
            let _ = get_computer_use_manager(&state).pause_active();
            state
                .vision
                .esc_active
                .store(false, std::sync::atomic::Ordering::Relaxed);
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "vision_safety".to_string(),
                message: "Paused desktop automation — you have control.".to_string(),
                spoken_feedback: Some("Paused. You have control.".to_string()),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "save_memory" => {
            let saved = state
                .vision_orchestrator
                .memory
                .maybe_capture_explicit_memory(&cleaned);
            let msg = if let Some(item) = saved {
                let _ = app.emit(
                    "alpha://vision2-event",
                    json!({
                        "session_id": state.vision_orchestrator.active_session_id(),
                        "task_id": "",
                        "timestamp_ms": Utc::now().timestamp_millis(),
                        "event_type": "vision.memory.updated",
                        "payload": { "item_id": item.id }
                    }),
                );
                format!("Remembered: {}", item.content)
            } else {
                "Could not extract a memory note from that phrase.".to_string()
            };
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "vision_memory".to_string(),
                message: msg.clone(),
                spoken_feedback: Some(msg),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "scroll_down" | "scroll_up" => {
            let delta = if intent.action == "scroll_down" { -4 } else { 4 };
            #[cfg(target_os = "windows")]
            let _ = alpha_sys::windows::desktop::send_mouse_scroll(0, delta);
            #[cfg(not(target_os = "windows"))]
            let _ = delta;
            let dir = if intent.action == "scroll_down" { "down" } else { "up" };
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "desktop_scroll".to_string(),
                message: format!("Scrolled {dir}."),
                spoken_feedback: Some(format!("Scrolled {dir}.")),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "resume" => {
            let _ = state.vision.runtime.resume("voice_user");
            let _ = get_computer_use_manager(&state).resume_active();
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "vision_safety".to_string(),
                message: "Resumed desktop session.".to_string(),
                spoken_feedback: Some("Resumed.".to_string()),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "repeat_last" => {
            let last = vm
                .last_spoken()
                .unwrap_or_else(|| "Nothing spoken yet in this session.".to_string());
            let _ = vm.speak(&last);
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "tts".to_string(),
                message: last.clone(),
                spoken_feedback: Some(last),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "adjust_speech_rate" => {
            let delta = intent.speech_rate_delta.unwrap_or(0.0);
            let updated = vm.adjust_speech_rate(delta)?;
            let msg = format!("Speech speed set to {:.1}x.", updated.speech_rate);
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "voice_settings".to_string(),
                message: msg.clone(),
                spoken_feedback: Some(msg),
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "mute_mic" => {
            vm.cancel_recording();
            let _ = vm.set_hands_free(false);
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "voice_settings".to_string(),
                message: "Microphone muted and hands-free listening disabled.".to_string(),
                spoken_feedback: None,
                navigate_to: None,
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "vision_guide" => {
            let res = vision_bridge::run_mode_impl(
                &app,
                &state.vision,
                "guide",
                cleaned,
                Some("primary".to_string()),
                None,
                None,
            )?;
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "alpha_vision".to_string(),
                message: res.summary.clone(),
                spoken_feedback: Some(res.summary),
                navigate_to: Some("vision".to_string()),
                prompt_to_dispatch: None,
                vision_mode: Some("guide".to_string()),
                cancelled_executions: 0,
            }
        }
        "open_app" | "vision_act" => {
            let chosen_mode = vision_mode
                .as_deref()
                .unwrap_or(if intent.requires_confirmation { "dry_run" } else { "dry_run" });
            let res = vision_bridge::run_mode_impl(
                &app,
                &state.vision,
                chosen_mode,
                cleaned,
                Some("primary".to_string()),
                intent.target_app.clone(),
                None,
            )?;
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "alpha_vision".to_string(),
                message: res.summary.clone(),
                spoken_feedback: Some(res.summary),
                navigate_to: Some("vision".to_string()),
                prompt_to_dispatch: None,
                vision_mode: Some(chosen_mode.to_string()),
                cancelled_executions: 0,
            }
        }
        "summarize_agents" => {
            let snap = get_agents_snapshot(state.clone()).await?;
            let msg = if snap.agents.is_empty() {
                "No agents are currently running.".to_string()
            } else {
                let parts: Vec<String> = snap
                    .agents
                    .iter()
                    .take(5)
                    .map(|a| format!("{} is {}", a.label, a.status))
                    .collect();
                format!("{}.", parts.join(", "))
            };
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "agents".to_string(),
                message: msg.clone(),
                spoken_feedback: Some(msg),
                navigate_to: Some("agents".to_string()),
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        "switch_model" => {
            let hint = intent.model_hint.clone().unwrap_or_default();
            let msg = format!("Opening Settings → Models & providers to match '{hint}'.");
            VoiceCommandOutcome {
                intent,
                handled: true,
                routed_to: "providers".to_string(),
                message: msg.clone(),
                spoken_feedback: Some(msg),
                navigate_to: Some("settings".to_string()),
                prompt_to_dispatch: None,
                vision_mode: None,
                cancelled_executions: 0,
            }
        }
        _ => VoiceCommandOutcome {
            handled: false,
            routed_to: "composer".to_string(),
            message: format!("Ready to run: {}", intent.cleaned_text),
            spoken_feedback: None,
            navigate_to: None,
            prompt_to_dispatch: Some(intent.cleaned_text.clone()),
            vision_mode: None,
            cancelled_executions: 0,
            intent,
        },
    };

    if want_speak {
        if let Some(ref text) = outcome.spoken_feedback {
            let _ = vm.speak(text);
        }
    }
    Ok(outcome)
}

#[tauri::command]
fn desktop_list_tools() -> Vec<provider_adapter::ToolSpec> {
    desktop_tools::desktop_tool_specs()
}

#[tauri::command]
fn desktop_list_drives() -> Vec<Value> {
    desktop_tools::list_available_drives()
}

#[tauri::command]
fn desktop_list_dynamic_apps() -> Vec<desktop_tools::DynamicAppEntry> {
    desktop_tools::discover_dynamic_apps()
}

#[tauri::command]
fn terminal_list_sessions(
    state: tauri::State<'_, AppState>,
) -> Vec<desktop_tools::TerminalSessionInfo> {
    state.terminal_sessions.list_sessions()
}

#[tauri::command]
fn terminal_stop_all(state: tauri::State<'_, AppState>) {
    state.terminal_sessions.stop_all();
}

#[tauri::command]
async fn desktop_tool_call(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    name: String,
    arguments: Value,
    cwd: Option<String>,
) -> Result<execution_tools::ToolExecutionOutput, String> {
    if !desktop_tools::is_desktop_tool_name(&name) {
        return Err(format!("Unknown desktop tool '{name}'."));
    }
    companion_overlay::emit_companion_cursor_hint(&app, &name, &arguments);
    let cwd_path = cwd
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    Ok(desktop_tools::dispatch_desktop_tool(
        &name,
        &arguments,
        cwd_path.as_deref(),
        &state.vision.runtime,
        &state.terminal_sessions,
    )
    .await)
}

#[tauri::command]
fn companion_toggle(app: tauri::AppHandle) -> Result<bool, String> {
    companion_overlay::toggle_companion_window(&app, &alpha_home())
}

#[tauri::command]
fn companion_show(app: tauri::AppHandle) -> Result<bool, String> {
    companion_overlay::show_companion_window(&app, &alpha_home())
}

#[tauri::command]
fn companion_hide(app: tauri::AppHandle) -> Result<bool, String> {
    companion_overlay::hide_companion_window(&app)
}

#[tauri::command]
fn companion_open_vision(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
    let _ = app.emit("alpha://open-vision", json!({}));
    Ok(())
}

#[tauri::command]
fn companion_set_expanded(app: tauri::AppHandle, expanded: bool) -> Result<bool, String> {
    companion_overlay::set_companion_expanded_window(&app, &alpha_home(), expanded)
}

#[tauri::command]
fn companion_set_position(x: i32, y: i32) -> Result<companion_overlay::CompanionPosition, String> {
    companion_overlay::save_companion_pos(&alpha_home(), x, y)
}

#[tauri::command]
async fn github_status() -> github_integration::GitHubAuthStatus {
    github_integration::github_status_impl().await
}

#[tauri::command]
fn github_list_repos(
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<github_integration::GitHubRepo>, String> {
    github_integration::github_list_repos_impl(query.as_deref(), limit.unwrap_or(20))
}

#[tauri::command]
fn github_list_branches(repo: String) -> Result<Value, String> {
    github_integration::github_list_branches_impl(&repo)
}

#[tauri::command]
fn github_list_commits(repo: String, limit: Option<usize>) -> Result<Value, String> {
    github_integration::github_list_commits_impl(&repo, limit.unwrap_or(10))
}

#[tauri::command]
fn github_list_issues(
    repo: String,
    state: Option<String>,
    limit: Option<usize>,
) -> Result<Value, String> {
    github_integration::github_list_issues_impl(
        &repo,
        state.as_deref().unwrap_or("open"),
        limit.unwrap_or(15),
    )
}

#[tauri::command]
fn github_list_prs(
    repo: String,
    state: Option<String>,
    limit: Option<usize>,
) -> Result<Value, String> {
    github_integration::github_list_prs_impl(
        &repo,
        state.as_deref().unwrap_or("open"),
        limit.unwrap_or(15),
    )
}

#[tauri::command]
fn github_get_repo_tree(repo: String, path: Option<String>) -> Result<Value, String> {
    github_integration::github_get_repo_tree_impl(&repo, path.as_deref())
}

#[tauri::command]
fn github_clone_repo(repo: String, dest_dir: String) -> Result<Value, String> {
    github_integration::github_clone_repo_impl(&repo, &dest_dir)
}

#[tauri::command]
fn github_create_pr(
    repo_dir: String,
    title: String,
    body: String,
    base: Option<String>,
    confirmed: bool,
) -> Result<Value, String> {
    github_integration::github_create_pr_impl(&repo_dir, &title, &body, base.as_deref(), confirmed)
}

fn cw_store() -> conversation_workspace::ConversationWorkspaceStore {
    conversation_workspace::ConversationWorkspaceStore::with_root(
        conversation_workspace::ConversationWorkspaceStore::default_root(&alpha_home()),
    )
}

#[tauri::command]
fn cw_ensure_workspace(
    conversation_id: String,
    title: String,
    linked_workspace_path: Option<String>,
) -> Result<conversation_workspace::ConversationWorkspaceMeta, String> {
    cw_store().ensure_workspace(&conversation_id, &title, linked_workspace_path.as_deref())
}

#[tauri::command]
fn cw_get_workspace(
    conversation_id: String,
) -> Result<Option<conversation_workspace::ConversationWorkspaceMeta>, String> {
    cw_store().get_workspace(&conversation_id)
}

#[tauri::command]
fn cw_list_workspaces() -> Vec<conversation_workspace::ConversationWorkspaceMeta> {
    cw_store().list_workspaces()
}

#[tauri::command]
fn cw_rename_workspace(
    conversation_id: String,
    new_title: String,
) -> Result<conversation_workspace::ConversationWorkspaceMeta, String> {
    cw_store().rename_workspace(&conversation_id, &new_title)
}

#[tauri::command]
fn cw_link_project(
    conversation_id: String,
    project_path: Option<String>,
) -> Result<conversation_workspace::ConversationWorkspaceMeta, String> {
    cw_store().link_project(&conversation_id, project_path.as_deref())
}

#[tauri::command]
fn cw_delete_workspace(conversation_id: String, delete_folder: bool) -> Result<bool, String> {
    cw_store().delete_workspace(&conversation_id, delete_folder)
}

#[tauri::command]
fn cw_get_memory(
    conversation_id: String,
) -> Result<conversation_workspace::ConversationMemory, String> {
    cw_store().get_memory(&conversation_id)
}

#[tauri::command]
fn cw_update_memory(
    conversation_id: String,
    patch: conversation_workspace::ConversationMemoryPatch,
) -> Result<conversation_workspace::ConversationMemory, String> {
    cw_store().update_memory(&conversation_id, patch)
}

#[tauri::command]
fn cw_clear_memory(
    conversation_id: String,
) -> Result<conversation_workspace::ConversationMemory, String> {
    cw_store().clear_memory(&conversation_id)
}

#[tauri::command]
fn cw_get_file_changes(
    conversation_id: String,
) -> Result<Vec<conversation_workspace::ConversationFileChange>, String> {
    cw_store().get_file_changes(&conversation_id)
}

#[tauri::command]
fn cw_record_file_change(
    conversation_id: String,
    path: String,
    status: String,
    summary: Option<String>,
) -> Result<Vec<conversation_workspace::ConversationFileChange>, String> {
    cw_store().record_file_change(&conversation_id, &path, &status, summary.as_deref(), None, None)
}

#[tauri::command]
fn cw_clear_file_changes(conversation_id: String) -> Result<(), String> {
    cw_store().clear_file_changes(&conversation_id)
}

#[tauri::command]
fn cw_list_files(
    conversation_id: String,
    subdir: Option<String>,
) -> Result<Vec<conversation_workspace::WorkspaceFileEntry>, String> {
    cw_store().list_files(&conversation_id, subdir.as_deref())
}

#[tauri::command]
fn cw_read_file(conversation_id: String, rel_path: String) -> Result<String, String> {
    cw_store().read_file(&conversation_id, &rel_path)
}

#[tauri::command]
fn cw_write_file(
    conversation_id: String,
    rel_path: String,
    content: String,
) -> Result<conversation_workspace::ConversationFileChange, String> {
    cw_store().write_file(&conversation_id, &rel_path, &content)
}

#[tauri::command]
fn cw_delete_file(conversation_id: String, rel_path: String) -> Result<(), String> {
    cw_store().delete_file(&conversation_id, &rel_path)
}

#[tauri::command]
fn cw_diff_file(conversation_id: String, rel_path: String) -> Result<String, String> {
    cw_store().diff_file(&conversation_id, &rel_path)
}

#[tauri::command]
fn github_oauth_launch_browser() -> Result<String, String> {
    github_integration::github_oauth_launch_browser_impl()
}

#[tauri::command]
async fn github_oauth_start_device(client_id: Option<String>) -> Result<Value, String> {
    github_integration::github_oauth_start_device_impl(client_id.as_deref()).await
}

#[tauri::command]
async fn github_oauth_poll_device(client_id: String, device_code: String) -> Result<Value, String> {
    github_integration::github_oauth_poll_device_impl(&client_id, &device_code).await
}

#[tauri::command]
fn github_disconnect() -> Result<String, String> {
    github_integration::github_disconnect_impl()
}

#[tauri::command]
fn github_create_repo(
    name: String,
    description: Option<String>,
    is_private: bool,
    init_readme: bool,
    gitignore_template: Option<String>,
    license_template: Option<String>,
) -> Result<Value, String> {
    github_integration::github_create_repo_impl(
        &name,
        description.as_deref(),
        is_private,
        init_readme,
        gitignore_template.as_deref(),
        license_template.as_deref(),
    )
}

#[tauri::command]
fn github_publish_local_repo(
    local_path: String,
    name: String,
    description: Option<String>,
    is_private: bool,
) -> Result<Value, String> {
    github_integration::github_publish_local_repo_impl(
        &local_path,
        &name,
        description.as_deref(),
        is_private,
    )
}

#[tauri::command]
fn github_pr_files(repo: String, pr_number: u32) -> Result<Value, String> {
    github_integration::github_pr_files_impl(&repo, pr_number)
}

#[tauri::command]
fn github_merge_pr(
    repo: String,
    pr_number: u32,
    method: String,
    confirmed: bool,
) -> Result<Value, String> {
    github_integration::github_merge_pr_impl(&repo, pr_number, &method, confirmed)
}

#[tauri::command]
fn github_create_issue(
    repo: String,
    title: String,
    body: String,
    labels: Vec<String>,
) -> Result<Value, String> {
    github_integration::github_create_issue_impl(&repo, &title, &body, &labels)
}

#[tauri::command]
fn github_edit_issue(
    repo: String,
    number: u32,
    title: Option<String>,
    body: Option<String>,
    add_labels: Vec<String>,
    assignees: Vec<String>,
) -> Result<Value, String> {
    github_integration::github_edit_issue_impl(
        &repo,
        number,
        title.as_deref(),
        body.as_deref(),
        &add_labels,
        &assignees,
    )
}

#[tauri::command]
fn github_set_issue_state(repo: String, number: u32, closed: bool) -> Result<Value, String> {
    github_integration::github_set_issue_state_impl(&repo, number, closed)
}

#[tauri::command]
fn git_ws_status(path: String) -> Result<git_workspace::GitRepoStatus, String> {
    git_workspace::git_status_detailed_impl(&path)
}

#[tauri::command]
fn git_ws_init(path: String) -> Result<String, String> {
    git_workspace::git_init_repo_impl(&path)
}

#[tauri::command]
fn git_ws_stage(path: String, files: Vec<String>, unstage: bool) -> Result<(), String> {
    git_workspace::git_stage_impl(&path, &files, unstage)
}

#[tauri::command]
fn git_ws_discard_file(path: String, file: String, confirmed: bool) -> Result<(), String> {
    git_workspace::git_discard_file_impl(&path, &file, confirmed)
}

#[tauri::command]
fn git_ws_commit(path: String, message: String) -> Result<String, String> {
    git_workspace::git_commit_impl(&path, &message)
}

#[tauri::command]
fn git_ws_remote_op(path: String, op: String) -> Result<String, String> {
    git_workspace::git_remote_op_impl(&path, &op)
}

#[tauri::command]
fn git_ws_diff(path: String, file: Option<String>, staged: bool) -> Result<String, String> {
    git_workspace::git_diff_detailed_impl(&path, file.as_deref(), staged)
}

#[tauri::command]
fn git_ws_commits(path: String, limit: Option<usize>) -> Result<Vec<git_workspace::GitCommitItem>, String> {
    git_workspace::git_list_commits_local_impl(&path, limit.unwrap_or(20))
}

#[tauri::command]
fn git_ws_branches(path: String) -> Result<Vec<git_workspace::GitBranchInfo>, String> {
    git_workspace::git_list_branches_full_impl(&path)
}

#[tauri::command]
fn git_ws_create_branch(path: String, name: String, checkout: bool) -> Result<String, String> {
    git_workspace::git_create_branch_impl(&path, &name, checkout)
}

#[tauri::command]
fn git_ws_switch_branch(path: String, name: String) -> Result<String, String> {
    git_workspace::git_switch_branch_impl(&path, &name)
}

#[tauri::command]
fn git_ws_rename_branch(path: String, old_name: String, new_name: String) -> Result<(), String> {
    git_workspace::git_rename_branch_impl(&path, &old_name, &new_name)
}

#[tauri::command]
fn git_ws_delete_branch(path: String, name: String, confirmed: bool) -> Result<(), String> {
    git_workspace::git_delete_branch_impl(&path, &name, confirmed)
}

#[tauri::command]
fn git_ws_merge_branch(path: String, source: String) -> Result<String, String> {
    git_workspace::git_merge_branch_impl(&path, &source)
}

#[tauri::command]
fn git_ws_branch_diff(path: String, base: String, compare: String) -> Result<String, String> {
    git_workspace::git_branch_diff_impl(&path, &base, &compare)
}

#[tauri::command]
fn github_prepare_context(repo: String) -> Result<Value, String> {
    github_integration::github_prepare_context_impl(&repo)
}

#[tauri::command]
fn vision2_get_context(
    state: tauri::State<'_, AppState>,
) -> vision_orchestrator::DesktopContext {
    state.vision_orchestrator.snapshot_context()
}

#[tauri::command]
fn vision2_get_ring_history(
    state: tauri::State<'_, AppState>,
) -> Vec<vision_orchestrator::ObservationSummary> {
    state.vision_orchestrator.ring_history()
}

// CRITICAL (Windows WebView2 stability): `vision2_start_perception`, `vision2_toggle_hud`,
// `vision2_set_hud_visible`, and `vision2_stop_all` MUST be `async fn` so Tauri executes
// `WebviewWindowBuilder::build()` and capture thread teardown OFF the main Windows UI thread,
// eliminating WebView2 message-loop deadlocks (`Application Hang` Id 1002) and aborts (`0xc0000409`).
#[tauri::command]
async fn vision2_start_perception(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    let started = state
        .vision_orchestrator
        .start_continuous_perception(app.clone(), Arc::clone(&state.vision.runtime));
    if let Err(e) = vision_orchestrator::set_vision_hud_visible(&app, true) {
        log_event("WARN", &format!("Vision HUD overlay unavailable: {e}"));
    }
    Ok(started)
}

#[tauri::command]
async fn vision2_stop_perception(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let orch = Arc::clone(&state.vision_orchestrator);
    let _ = tokio::task::spawn_blocking(move || orch.stop_continuous_perception()).await;
    Ok(())
}

#[tauri::command]
async fn vision2_execute_verified(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    tool_name: String,
    arguments: Value,
    cwd: Option<String>,
) -> Result<Value, String> {
    state
        .vision_orchestrator
        .execute_verified_action(
            Some(&app),
            &state.vision.runtime,
            &tool_name,
            &arguments,
            cwd.as_deref(),
        )
        .await
}

#[tauri::command]
fn vision2_validate_model(model_id: String, declared_vision: bool) -> Result<(), String> {
    vision_orchestrator::validate_vision_capability(&model_id, declared_vision)
}

#[tauri::command]
async fn vision2_toggle_hud(app: tauri::AppHandle) -> Result<bool, String> {
    vision_orchestrator::toggle_vision_hud_window(&app)
}

#[tauri::command]
fn vision2_get_messages(
    state: tauri::State<'_, AppState>,
    session_id: Option<String>,
) -> Vec<vision_orchestrator::VisionMemoryMessage> {
    state
        .vision_orchestrator
        .memory
        .get_messages(session_id.as_deref())
}

#[tauri::command]
fn vision2_new_session(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> String {
    state.vision_orchestrator.new_session(Some(&app))
}

#[tauri::command]
fn vision2_get_tasks(
    state: tauri::State<'_, AppState>,
) -> Vec<vision_orchestrator::VisionTaskRecord> {
    state.vision_orchestrator.memory.list_tasks()
}

#[tauri::command]
fn vision2_cancel_active(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> bool {
    state.vision_orchestrator.cancel_active(Some(&app))
}

#[tauri::command]
fn vision2_get_capture_stats(
    state: tauri::State<'_, AppState>,
) -> alpha_vision::dxgi_capture::CapturePipelineSnapshot {
    state.vision_orchestrator.capture_stats()
}

#[tauri::command]
fn vision2_set_resource_profile(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    profile: String,
) -> alpha_vision::dxgi_capture::CapturePipelineSnapshot {
    let parsed = alpha_vision::adaptive_capture::ResourceProfile::from_str_lossy(&profile);
    state.vision_orchestrator.capture_pipeline.set_resource_profile(parsed);
    get_jarvis_manager(&state).set_resource_profile(parsed.as_str().to_string(), Some(&app));
    state.vision_orchestrator.capture_stats()
}

#[tauri::command]
fn vision2_get_resource_profile(
    state: tauri::State<'_, AppState>,
) -> String {
    state
        .vision_orchestrator
        .capture_pipeline
        .resource_profile()
        .as_str()
        .to_string()
}

#[tauri::command]
fn vision2_list_providers() -> Vec<vision_cli_runner::VisionProviderOption> {
    let entries = registry_with_prefs();
    vision_cli_runner::list_vision_providers(&entries)
}

#[tauri::command]
async fn vision2_discover_cli_models(
    runtime_id: String,
) -> vision_cli_runner::CliModelDiscoveryReply {
    vision_cli_runner::discover_cli_models(&runtime_id).await
}

#[tauri::command]
async fn vision2_set_hud_visible(app: tauri::AppHandle, visible: bool) -> Result<bool, String> {
    vision_orchestrator::set_vision_hud_visible(&app, visible)
}

#[tauri::command]
fn vision2_set_hud_pill_rect(x: f64, y: f64, width: f64, height: f64) {
    vision_orchestrator::set_vision_hud_pill_rect(x, y, width, height);
}

#[tauri::command]
fn vision2_list_memory(
    state: tauri::State<'_, AppState>,
    query: Option<String>,
    category: Option<String>,
) -> Vec<vision_orchestrator::VisionMemoryItem> {
    state
        .vision_orchestrator
        .memory
        .list_items(query.as_deref(), category.as_deref())
}

#[tauri::command]
fn vision2_add_memory(
    state: tauri::State<'_, AppState>,
    category: String,
    content: String,
    pinned: Option<bool>,
) -> Result<vision_orchestrator::VisionMemoryItem, String> {
    state
        .vision_orchestrator
        .memory
        .add_item(&category, &content, pinned.unwrap_or(false), "user")
}

#[tauri::command]
fn vision2_toggle_memory_pin(
    state: tauri::State<'_, AppState>,
    item_id: String,
) -> Option<vision_orchestrator::VisionMemoryItem> {
    state.vision_orchestrator.memory.toggle_pin(&item_id)
}

#[tauri::command]
fn vision2_delete_memory(state: tauri::State<'_, AppState>, item_id: String) -> bool {
    state.vision_orchestrator.memory.delete_item(&item_id)
}

#[tauri::command]
fn vision2_clear_memory(state: tauri::State<'_, AppState>) -> usize {
    state.vision_orchestrator.memory.clear_items()
}

#[tauri::command]
async fn vision2_stop_all(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<bool, String> {
    if let Ok(guard) = state.voice.lock() {
        if let Some(vm) = guard.as_ref() {
            vm.stop_mic(Some(app.clone()));
            vm.stop_speaking();
        }
    }
    let orch = Arc::clone(&state.vision_orchestrator);
    let _ = tokio::task::spawn_blocking(move || orch.stop_continuous_perception()).await;
    let cancelled = state.vision_orchestrator.cancel_active(Some(&app));
    let _ = get_jarvis_manager(&state).interrupt("Vision stopped", Some(&app));
    let _ = vision_orchestrator::set_vision_hud_visible(&app, false);
    let _ = app.emit("alpha://companion-cursor", json!({ "kind": "idle", "label": "" }));
    Ok(cancelled)
}

pub fn run() {
    logger::init_logging(&alpha_home());

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            let handle = app.handle().clone();
            let daemon = Arc::clone(&app.state::<AppState>().daemon);
            let daemon_session = Arc::clone(&app.state::<AppState>().daemon_session);
            let session_handle = app.handle().clone();
            let perms_store = Arc::clone(&app.state::<AppState>().permissions);
            let perm_handle_req = app.handle().clone();
            let perm_handle_upd = app.handle().clone();
            let swarm_orch = Arc::clone(&app.state::<AppState>().swarm_orchestrator);
            let swarm_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                daemon
                    .set_event_callback(Arc::new(move |ev| {
                        let _ = handle.emit("alpha://daemon-event", ev);
                    }))
                    .await;
                daemon_session
                    .set_event_callback(Arc::new(move |ev| {
                        let _ = session_handle.emit("alpha://daemon-session-event", ev);
                    }))
                    .await;
                perms_store
                    .set_callbacks(
                        Arc::new(move |req| {
                            let _ = perm_handle_req.emit("alpha://permission-approval", &req);
                        }),
                        Arc::new(move |scope_id| {
                            let _ = perm_handle_upd.emit("alpha://permission-updated", scope_id);
                        }),
                    )
                    .await;
                swarm_orch
                    .set_event_callback(Arc::new(move |run| {
                        let _ = swarm_handle.emit("alpha://swarm-event", &run);
                    }))
                    .await;
            });
            // Initialize authoritative execution manager & reconcile stale runs from prior crash/close.
            let state = app.state::<AppState>();
            if let Err(e) = get_or_init_execution_manager(&state, Some(app.handle())) {
                log_event("WARN", &format!("Could not initialize execution manager on startup: {e}"));
            }
            let _ = vision_bridge::exclude_overlay_only_from_capture(app.handle(), &state.vision);
            vision_bridge::start_global_hotkey_thread(
                app.handle().clone(),
                alpha_home(),
                &state.vision,
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_overview,
            list_projects,
            create_project,
            import_project,
            update_project_flags,
            remove_project,
            get_workspace_snapshot,
            list_workspace_dir,
            read_workspace_file,
            stat_attachment_files,
            run_project_tests,
            run_workspace_command,
            submit_prompt,
            stop_submitted_task,
            start_execution,
            cancel_execution,
            retry_execution,
            continue_execution,
            list_executions,
            get_execution_detail,
            list_execution_sessions,
            get_agents_snapshot,
            daemon_status,
            daemon_reconnect,
            get_agent_detail,
            control_agent,
            send_agent_message,
            get_swarm_traffic,
            list_daemon_models,
            list_providers_registry,
            save_custom_provider,
            remove_custom_provider,
            set_provider_model,
            add_manual_provider_model,
            diagnose_provider,
            test_provider_generation,
            create_conversation,
            list_conversations,
            get_conversation,
            rename_conversation,
            archive_conversation,
            delete_conversation,
            set_active_conversation,
            add_conversation_message,
            update_conversation_message,
            get_conversation_messages,
            search_conversations,
            probe_provider_endpoint,
            discover_provider_models,
            list_agent_profiles,
            save_agent_profile,
            remove_agent_profile,
            vision_list_monitors,
            vision_capture_gated,
            vision_embedded_status,
            vision_run_mode,
            vision_approve_plan,
            vision_take_control,
            vision_embedded_action,
            vision_embedded_confirm,
            vision_embedded_set_profile,
            vision_list_windows,
            vision_frame_history,
            vision_clear_frame_history,
            vision_ground_target,
            vision_analyze_screen,
            vision_get_timeline,
            vision_clear_timeline,
            ollama_get_status,
            ollama_save_config,
            ollama_load_model,
            ollama_unload_model,
            ollama_unload_all,
            ollama_vision_analyze,
            ollama_chat_local,
            vision_get_unified_observation,
            vision_discover_apps,
            vision_start_autonomous_task,
            vision_pause_task,
            vision_resume_task,
            vision_cancel_task,
            vision_approve_step,
            vision_get_task_history,
            toggle_command_bar,
            get_command_bar_position,
            set_command_bar_position,
            resize_command_bar,
            set_command_bar_expanded,
            show_command_bar,
            hide_command_bar,
            get_orchestration_config,
            save_orchestration_config,
            toggle_favorite_model,
            record_recent_model,
            set_conversation_model,
            jarvis_get_state,
            jarvis_set_vision_model,
            jarvis_set_reasoning_model,
            jarvis_set_modality,
            jarvis_set_session_mode,
            jarvis_new_conversation,
            jarvis_set_conversation,
            jarvis_set_partial_subtitle,
            jarvis_interrupt,
            jarvis_respond_approval,
            jarvis_submit_input,
            voice_get_status,
            voice_get_settings,
            voice_save_settings,
            voice_list_devices,
            voice_list_voices,
            voice_start_recording,
            start_mic,
            stop_mic,
            voice_stop_recording,
            voice_cancel_recording,
            voice_process_transcript,
            voice_speak,
            voice_stop_speaking,
            voice_interrupt_all,
            voice_set_hands_free,
            voice_set_wake_word,
            get_vision_status,
            vision_action,
            vision_confirm,
            vision_set_mic,
            vision_delegate_command,
            vision_get_perception,
            vision_get_frames,
            vision_set_policy,
            vision_observe_target,
            vision_run_verified_task,
            memory_commands::memory_get_stats,
            memory_commands::memory_list_projects,
            memory_commands::memory_list_collections,
            memory_commands::memory_list_items,
            memory_commands::memory_store_item,
            memory_commands::memory_delete_item,
            memory_commands::memory_delete_project,
            memory_commands::memory_search,
            memory_commands::memory_ingest_project,
            memory_commands::memory_cancel_ingest,
            memory_commands::memory_query_graph,
            memory_commands::memory_list_exclusions,
            memory_commands::memory_add_exclusion,
            memory_commands::memory_remove_exclusion,
            memory_commands::memory_get_privacy,
            memory_commands::memory_update_privacy,
            memory_commands::memory_list_jobs,
            memory_commands::memory_create_backup,
            memory_commands::memory_restore_backup,
            memory_commands::memory_assemble_context,
            memory_commands::memory_import_legacy,
            product_commands::product_list_workspaces,
            product_commands::product_get_workspace,
            product_commands::product_analyze_repository,
            product_commands::product_approve_roadmap_item,
            product_commands::product_update_quality_gate,
            product_commands::product_validate_roadmap,
            product_commands::product_export_plan,
            product_commands::product_generate_doc,
            product_commands::product_evaluate_release,
            product_commands::product_prepare_task_context,
            product_commands::product_attach_vision_verification,
            product_commands::product_plan_failure_recovery,
            list_activity,
            clear_activity,
            open_project_folder,
            get_settings,
            save_settings,
            save_provider_key,
            remove_provider_key,
            capture_screenshot_attachment,
            add_mcp_server,
            remove_mcp_server,
            launch_terminal_in_project,
            opencode_get_status,
            opencode_set_enabled,
            opencode_connect,
            opencode_disconnect,
            opencode_authenticate,
            opencode_launch_auth_login,
            opencode_new_session,
            opencode_select_model,
            opencode_cancel_task,
            opencode_respond_permission,
            start_daemon,
            parity_commands::daemon_ensure_running,
            parity_commands::daemon_list_sessions,
            parity_commands::daemon_attach_session,
            parity_commands::daemon_detach_session,
            parity_commands::daemon_get_session_snapshot,
            parity_commands::daemon_send_message,
            parity_commands::daemon_soft_interrupt,
            parity_commands::daemon_cancel_soft_interrupts,
            parity_commands::daemon_cancel_session,
            parity_commands::daemon_background_tool,
            parity_commands::daemon_stdin_response,
            parity_commands::daemon_input_shell,
            parity_commands::daemon_get_history,
            parity_commands::daemon_get_compacted_history,
            parity_commands::daemon_clear_session,
            parity_commands::daemon_rewind,
            parity_commands::daemon_rewind_undo,
            parity_commands::daemon_rename_session,
            parity_commands::daemon_set_session_saved,
            parity_commands::daemon_split_session,
            parity_commands::daemon_transfer_session,
            parity_commands::daemon_compact,
            parity_commands::daemon_get_todos,
            parity_commands::daemon_resume_all_sessions,
            parity_commands::daemon_get_model_catalog,
            parity_commands::daemon_refresh_models,
            parity_commands::daemon_set_model,
            parity_commands::daemon_set_route,
            parity_commands::list_cli_runtimes,
            parity_commands::get_cli_integrations_status,
            parity_commands::daemon_cycle_model,
            parity_commands::daemon_set_reasoning_effort,
            parity_commands::daemon_set_service_tier,
            parity_commands::daemon_set_transport,
            parity_commands::daemon_set_context_cap,
            parity_commands::daemon_set_compaction_mode,
            parity_commands::daemon_account_usage,
            parity_commands::daemon_switch_account,
            parity_commands::daemon_notify_auth_changed,
            parity_commands::daemon_list_tools,
            parity_commands::daemon_configure_tools,
            parity_commands::daemon_set_feature,
            parity_commands::daemon_set_agent_model,
            parity_commands::daemon_set_subagent_model,
            parity_commands::daemon_run_subagent,
            parity_commands::daemon_runtime_command,
            parity_commands::daemon_trigger_memory_extraction,
            parity_commands::daemon_comm_spawn,
            parity_commands::daemon_comm_assign_role,
            parity_commands::daemon_comm_plan_decision,
            parity_commands::daemon_comm_list_channels,
            parity_commands::daemon_reload_server,
            parity_commands::get_alpha_config,
            parity_commands::save_alpha_config_patch,
            parity_commands::export_full_config,
            parity_commands::import_full_config,
            parity_commands::list_skills,
            parity_commands::save_skill,
            parity_commands::read_skill_file,
            parity_commands::list_slash_commands,
            parity_commands::run_slash_command,
            parity_commands::write_workspace_file,
            parity_commands::delete_workspace_file,
            parity_commands::create_workspace_dir,
            parity_commands::get_workspace_git_diff,
            parity_commands::git_stage_files,
            parity_commands::git_revert_file,
            parity_commands::get_chat_models,
            parity_commands::set_chat_model,
            parity_commands::remove_chat_model,
            parity_commands::git_commit_changes,
            parity_commands::git_list_project_branches,
            parity_commands::git_checkout_project_branch,
            parity_commands::git_list_project_worktrees,
            parity_commands::search_workspace_files,
            parity_commands::launch_provider_login,
            permissions::permissions_get_state,
            permissions::permissions_set_preset,
            permissions::permissions_set_capability,
            permissions::permissions_revoke_capability,
            permissions::permissions_revoke_all,
            permissions::permissions_respond_approval,
            permissions::permissions_get_audit_log,
            permissions::permissions_clear_audit_log,
            alpha_swarm::swarm_get_available_agents,
            alpha_swarm::swarm_start_run,
            alpha_swarm::swarm_get_active_runs,
            alpha_swarm::swarm_cancel_run,
            desktop_list_tools,
            desktop_list_drives,
            desktop_list_dynamic_apps,
            terminal_list_sessions,
            terminal_stop_all,
            desktop_tool_call,
            companion_toggle,
            companion_show,
            companion_hide,
            companion_open_vision,
            companion_set_expanded,
            companion_set_position,
            github_status,
            github_list_repos,
            github_list_branches,
            github_list_commits,
            github_list_issues,
            github_list_prs,
            github_get_repo_tree,
            github_clone_repo,
            github_create_pr,
            github_prepare_context,
            cw_ensure_workspace,
            cw_get_workspace,
            cw_list_workspaces,
            cw_rename_workspace,
            cw_link_project,
            cw_delete_workspace,
            cw_get_memory,
            cw_update_memory,
            cw_clear_memory,
            cw_get_file_changes,
            cw_record_file_change,
            cw_clear_file_changes,
            cw_list_files,
            cw_read_file,
            cw_write_file,
            cw_delete_file,
            cw_diff_file,
            github_oauth_launch_browser,
            github_oauth_start_device,
            github_oauth_poll_device,
            github_disconnect,
            github_create_repo,
            github_publish_local_repo,
            github_pr_files,
            github_merge_pr,
            github_create_issue,
            github_edit_issue,
            github_set_issue_state,
            git_ws_status,
            git_ws_init,
            git_ws_stage,
            git_ws_discard_file,
            git_ws_commit,
            git_ws_remote_op,
            git_ws_diff,
            git_ws_commits,
            git_ws_branches,
            git_ws_create_branch,
            git_ws_switch_branch,
            git_ws_rename_branch,
            git_ws_delete_branch,
            git_ws_merge_branch,
            git_ws_branch_diff,
            resolve_workspace_abs_path,
            open_file_in_os,
            reveal_file_in_explorer,
            open_parent_in_explorer,
            vision2_get_context,
            vision2_get_ring_history,
            vision2_start_perception,
            vision2_stop_perception,
            vision2_execute_verified,
            vision2_validate_model,
            vision2_toggle_hud,
            vision2_get_messages,
            vision2_new_session,
            vision2_get_tasks,
            vision2_cancel_active,
            vision2_get_capture_stats,
            vision2_set_resource_profile,
            vision2_get_resource_profile,
            vision2_list_providers,
            vision2_discover_cli_models,
            vision2_set_hud_visible,
            vision2_set_hud_pill_rect,
            vision2_list_memory,
            vision2_add_memory,
            vision2_toggle_memory_pin,
            vision2_delete_memory,
            vision2_clear_memory,
            vision2_stop_all,
        ])
        .build(tauri::generate_context!())
        .expect("error while building ALPHA CODE Desktop");

    app.run(|handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            log_event("INFO", "Shutting down execution harness, daemon client, and managed child processes");
            let state = handle.state::<AppState>();
            state.vision_orchestrator.stop_continuous_perception();
            let _ = state.vision_orchestrator.cancel_active(None);
            let _ = get_jarvis_manager(&state).interrupt("App exit", None);
            // Do NOT call WebviewWindow hide/destroy during RunEvent::Exit (triggers tao 0xc0000409 on Windows).
            vision_orchestrator::stop_hud_hit_test();
            state
                .vision
                .hotkey_stop
                .store(true, std::sync::atomic::Ordering::Relaxed);
            state
                .vision
                .esc_active
                .store(false, std::sync::atomic::Ordering::Relaxed);
            if let Ok(guard) = state.voice.lock() {
                if let Some(vm) = guard.as_ref() {
                    vm.shutdown();
                }
            }
            let exec_mgr = state.execution_manager.lock().ok().and_then(|g| g.clone());
            let daemon = Arc::clone(&state.daemon);
            let daemon_session = Arc::clone(&state.daemon_session);
            let opencode = state.opencode.lock().ok().and_then(|g| g.clone());
            tauri::async_runtime::block_on(async move {
                if let Some(mgr) = exec_mgr {
                    mgr.shutdown_all().await;
                }
                if let Some(oc) = opencode {
                    oc.disconnect(None).await;
                }
                daemon_session.disconnect_all().await;
                daemon.disconnect().await;
            });
            cleanup_children(&state);
        }
    });
}

#[cfg(test)]
mod execution_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn parses_all_five_vision_fields_from_real_schema() {
        let status_json = json!({
            "status": {
                "capabilities": { "os": "windows", "display_server": "win32-gdi-dwm", "screen_capture": true, "mouse_control": true, "keyboard_control": true, "unsupported_reasons": [] },
                "safety": {
                    "state": "REVIEWING",
                    "active_lease": { "lease_id": 1, "owner_agent_id": "qa_agent", "acquired_at_ms": 100 },
                    "last_stop_reason": "user halt",
                    "pending_confirmation": {
                        "ticket_id": 7,
                        "summary": "type_text: action explicitly flagged destructive",
                        "reason": "action explicitly flagged destructive"
                    },
                    "audit_tail": [
                        { "seq": 1, "timestamp_ms": 1, "actor": "a", "event": "lease_acquired", "detail": "ok" },
                        { "seq": 2, "timestamp_ms": 2, "actor": "a", "event": "reviewing_required", "detail": "stop" }
                    ]
                },
                "provider": { "provider": "ollama", "model": "qwen2.5-vl", "local_only": false },
                "voice": { "mode": "text_only", "mic_streaming": false },
                "hud_exclusion_active": true
            },
            "preview_data_url": null
        });
        let windows_json = json!({
            "windows": [
                { "id": 10, "title": "BG", "pid": 1, "rect": { "width": 100, "height": 100 }, "is_foreground": false },
                { "id": 11, "title": "Editor", "pid": 2, "rect": { "width": 800, "height": 600 }, "is_foreground": true }
            ]
        });
        let wins = parse_vision_windows_json(&windows_json);
        let vs = parse_vision_status_json("127.0.0.1:8791", &status_json, wins, false);
        assert_eq!(vs.active_agent.as_deref(), Some("qa_agent"));
        assert_eq!(vs.active_action.as_deref(), Some("user halt"));
        assert_eq!(vs.active_window.as_deref(), Some("Editor"));
        assert_eq!(
            vs.pending_approval.as_ref().map(|p| p.action_summary.as_str()),
            Some("type_text: action explicitly flagged destructive")
        );
        assert_eq!(vs.audit_log.len(), 2);
        assert_eq!(vs.audit_log[0].event, "reviewing_required");
        assert!(!vs.local_only);
        assert_eq!(vs.voice_mode, "text_only");
    }

    #[test]
    fn parses_swarm_array_members_with_bom_and_terminal_states() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-desktop-swarm-test-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("swarm-1.json");
        let payload = "\u{FEFF}".to_string()
            + &json!({
                "swarm_id": "swarm-1",
                "members": [
                    { "session_id": "w1", "friendly_name": "Worker One", "role": "agent", "status": "working", "task_label": "Build UI" },
                    { "session_id": "w2", "friendly_name": "Worker Two", "role": "agent", "status": "completed", "latest_completion_report": "Done" },
                    { "session_id": "w3", "role": "agent", "status": "failed", "detail": "Timeout" },
                    { "session_id": "w4", "role": "agent", "status": "stopped" }
                ],
                "plan": {
                    "items": [
                        { "id": "t1", "content": "Task 1", "status": "running", "priority": "high", "assigned_to": "w1", "blocked_by": [] }
                    ]
                }
            })
            .to_string();
        fs::write(&file, payload.as_bytes()).unwrap();

        let snap = parse_agents_snapshot_dir(&dir, 3);
        assert_eq!(snap.swarms_loaded, 1);
        assert_eq!(snap.agents.len(), 4);
        assert_eq!(snap.tasks.len(), 1);
        assert_eq!(snap.agents[0].status, "working");
        assert_eq!(snap.agents[1].status, "completed");
        assert_eq!(snap.agents[1].output_tail.as_deref(), Some("Done"));
        assert_eq!(snap.agents[2].status, "failed");
        assert_eq!(snap.agents[3].status, "stopped");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn counts_only_alive_pid_files() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-desktop-pid-test-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let my_pid = std::process::id();
        fs::write(dir.join("alive_session"), my_pid.to_string()).unwrap();
        fs::write(dir.join("dead_session"), "99999999").unwrap();
        fs::write(dir.join("garbage"), "not-a-pid").unwrap();

        let mut sys = System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        assert_eq!(count_alive_pid_files(&dir, &sys), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn computes_honest_runtime_connection_states() {
        assert_eq!(compute_runtime_connection(false, 0, false), "offline");
        assert_eq!(compute_runtime_connection(true, 0, false), "degraded");
        assert_eq!(compute_runtime_connection(false, 0, true), "degraded");
        assert_eq!(compute_runtime_connection(true, 1, false), "connected");
    }

    #[test]
    fn builds_safe_windows_terminal_args_for_spaces_and_quotes() {
        let p = PathBuf::from(r"D:\My Projects\it's alpha");
        let (exe5, args5) = build_windows_terminal_args(&p, false);
        assert_eq!(exe5, "powershell.exe");
        assert_eq!(args5[0], "-NoExit");
        assert_eq!(args5[1], "-Command");
        assert_eq!(args5[2], r"Set-Location -LiteralPath 'D:\My Projects\it''s alpha'");

        let (exe7, args7) = build_windows_terminal_args(&p, true);
        assert_eq!(exe7, "pwsh.exe");
        assert_eq!(args7[1], "-WorkingDirectory");
        assert_eq!(args7[2], r"D:\My Projects\it's alpha");
    }

    #[test]
    fn vision_confirm_propagates_409_and_succeeds_on_200() {
        fn spawn_one_shot(status_line: &'static str, body: &'static str) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            std::thread::spawn(move || {
                if let Ok((mut s, _)) = listener.accept() {
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf);
                    let resp = format!(
                        "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes());
                }
            });
            addr
        }

        let rt = tokio::runtime::Runtime::new().unwrap();
        let addr_409 = spawn_one_shot("409 Conflict", r#"{"error":"ticket mismatch"}"#);
        let err = rt.block_on(post_vision_confirm(&addr_409, 999, true)).unwrap_err();
        assert!(err.contains("409"), "expected 409 in {err}");
        assert!(err.contains("ticket mismatch"), "expected body error in {err}");

        let addr_200 = spawn_one_shot("200 OK", r#"{"state":"IDLE"}"#);
        assert!(rt.block_on(post_vision_confirm(&addr_200, 1, true)).is_ok());
    }

    #[test]
    fn atomic_json_write_leaves_no_tmp_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-desktop-atomic-test-{}",
            Uuid::new_v4().simple()
        ));
        let path = dir.join("settings.json");
        write_json_atomic(&path, &json!({ "ok": true, "n": 42 })).unwrap();
        let parsed: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(parsed["n"], 42);
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn formats_prompt_with_mode_and_validates_attachment_paths() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-desktop-attach-test-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let ok_file = dir.join("notes.txt");
        let bad_env = dir.join(".env");
        fs::write(&ok_file, "hello").unwrap();
        fs::write(&bad_env, "SECRET=1").unwrap();

        let formatted = format_prompt_with_mode_and_attachments(
            "Explain code",
            "review",
            &[ok_file.display().to_string()],
        )
        .unwrap();
        assert!(formatted.contains("[Mode: Plan]"));
        assert!(formatted.contains("notes.txt"));
        assert!(validate_attachment_path(&bad_env.display().to_string()).is_err());
        assert!(validate_attachment_path(&dir.join("missing.txt").display().to_string()).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_authorized_file_path_handles_spaces_and_blocks_sensitive_files() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-explorer-path test-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let spaced = dir.join("my notes file.txt");
        let env_file = dir.join(".env");
        let canary = dir.join("protected-canary.txt");
        fs::write(&spaced, "ok").unwrap();
        fs::write(&env_file, "SECRET=1").unwrap();
        fs::write(&canary, "deny").unwrap();

        let resolved = resolve_authorized_file_path(None, &spaced.display().to_string()).unwrap();
        assert!(resolved.to_string_lossy().ends_with("my notes file.txt"));
        assert!(!resolved.to_string_lossy().starts_with(r"\\?\"));

        // Verify file:/// URI decoding with spaces and forward slashes (as emitted by Antigravity ACP).
        let file_uri = format!(
            "file:///{}",
            spaced.to_string_lossy().replace('\\', "/").replace(' ', "%20")
        );
        let uri_resolved = resolve_authorized_file_path(None, &file_uri).unwrap();
        assert_eq!(uri_resolved, resolved);

        // Verify directory resolution succeeds for Open in Explorer.
        assert!(resolve_authorized_file_path(None, &dir.display().to_string()).unwrap().is_dir());

        // Security boundary checks stay strict.
        assert!(resolve_authorized_file_path(None, &env_file.display().to_string()).is_err());
        assert!(resolve_authorized_file_path(None, &canary.display().to_string()).is_err());
        assert!(resolve_authorized_file_path(None, r"..\..\Windows\System32\cmd.exe").is_err());
        assert!(resolve_authorized_file_path(None, &dir.join("missing.txt").display().to_string()).is_err());

        let _ = fs::remove_dir_all(dir);
    }
}
