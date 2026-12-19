#![forbid(unsafe_code)]

mod models;

use chrono::Utc;
use models::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{Pid, System};
use uuid::Uuid;

#[derive(Default)]
struct AppState {
    vision_sidecar: Mutex<Option<Child>>,
    running_tasks: Mutex<HashMap<String, Child>>,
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

fn secrets_path() -> PathBuf {
    alpha_home().join("desktop-secrets.env")
}

fn mcp_config_path() -> PathBuf {
    alpha_home().join("mcp.json")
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
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    let data = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| format!("write failed: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename failed: {e}"))?;
    Ok(())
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
            detail: detail.into(),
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
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn stored_secret_keys() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(raw) = fs::read_to_string(secrets_path()) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, _)) = trimmed.split_once('=') {
                set.insert(k.trim().to_string());
            }
        }
    }
    set
}

fn provider_statuses() -> Vec<ProviderStatus> {
    let file_keys = stored_secret_keys();
    let specs: [(&str, &str, &str, &str, bool, &str); 6] = [
        ("anthropic", "Anthropic Claude", "Claude models via API key or CLI login", "ANTHROPIC_API_KEY", false, "claude-sonnet-4-5"),
        ("openai", "OpenAI / Codex", "GPT & Codex models via API key or OAuth", "OPENAI_API_KEY", false, "gpt-5"),
        ("gemini", "Google Gemini", "Gemini multimodal & coding models", "GEMINI_API_KEY", false, "gemini-2.5-pro"),
        ("openrouter", "OpenRouter", "Multi-vendor model aggregator", "OPENROUTER_API_KEY", false, "openrouter/auto"),
        ("deepseek", "DeepSeek", "DeepSeek chat & vision models", "DEEPSEEK_API_KEY", false, "deepseek-chat"),
        ("ollama", "Ollama (Local)", "Run models locally with zero cloud egress", "OLLAMA_HOST", true, "qwen2.5-coder"),
    ];
    let has_auth_file = alpha_home().join("auth.json").is_file()
        || alpha_home().join(".auth.json").is_file()
        || alpha_home().join(".openai-auth.json").is_file();

    specs
        .into_iter()
        .map(|(id, name, desc, env_var, local, default_model)| {
            let env_present = std::env::var(env_var)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false);
            let stored = file_keys.contains(env_var);
            ProviderStatus {
                id: id.to_string(),
                name: name.to_string(),
                description: desc.to_string(),
                env_var: env_var.to_string(),
                configured: env_present || stored || (has_auth_file && (id == "anthropic" || id == "openai")),
                local,
                default_model: default_model.to_string(),
            }
        })
        .collect()
}

fn is_sensitive_path(rel: &str) -> bool {
    let lower = rel.replace('\\', "/").to_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".pfx")
        || file_name.contains("auth.json")
        || lower.contains("credentials/")
        || lower.starts_with(".aws/")
        || file_name == "desktop-secrets.env"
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

fn count_dir_entries(path: &Path) -> usize {
    fs::read_dir(path)
        .map(|it| it.filter_map(Result::ok).count())
        .unwrap_or(0)
}

fn load_servers() -> Vec<DaemonServerInfo> {
    let path = alpha_home().join("servers.json");
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let val: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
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

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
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

async fn fetch_vision_status_internal(bind_addr: &str, managed: bool) -> VisionStatus {
    let client = match build_http_client() {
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
    let json: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return map_vision_offline(bind_addr, format!("invalid status reply: {e}"), managed),
    };
    let status = json.get("status").cloned().unwrap_or(Value::Null);
    let caps = status.get("capabilities").unwrap_or(&Value::Null);
    let safety = status.get("safety").unwrap_or(&Value::Null);
    let provider = status.get("provider").unwrap_or(&Value::Null);
    let voice = status.get("voice").unwrap_or(&Value::Null);

    let windows = fetch_vision_windows(&client, bind_addr).await;

    let audit_log: Vec<VisionAuditEntry> = safety
        .get("audit_log")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .rev()
                .take(40)
                .map(|e| VisionAuditEntry {
                    timestamp_ms: e.get("timestamp_ms").and_then(Value::as_u64).unwrap_or(0),
                    actor: e.get("actor").and_then(Value::as_str).unwrap_or("").to_string(),
                    event: e.get("event").or_else(|| e.get("action")).and_then(Value::as_str).unwrap_or("event").to_string(),
                    detail: e.get("detail").or_else(|| e.get("reason")).and_then(Value::as_str).unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let pending_approval = safety.get("pending_confirmation").and_then(|pc| {
        if pc.is_null() {
            return None;
        }
        Some(VisionApprovalPrompt {
            ticket_id: pc.get("ticket_id").and_then(Value::as_u64).unwrap_or(0),
            action_summary: pc.get("action_summary").and_then(Value::as_str).unwrap_or("Sensitive desktop action").to_string(),
            reason: pc.get("reason").and_then(Value::as_str).unwrap_or("Explicit approval required").to_string(),
            risk_level: pc.get("risk_level").and_then(Value::as_str).unwrap_or("high").to_string(),
        })
    });

    let active_window = windows.iter().find(|w| w.focused).map(|w| w.title.clone());
    let unsupported_reasons = caps
        .get("unsupported_reasons")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();

    VisionStatus {
        reachable: true,
        sidecar_managed: managed,
        bind_addr: bind_addr.to_string(),
        state: safety.get("state").and_then(Value::as_str).unwrap_or("IDLE").to_string(),
        os: caps.get("os").and_then(Value::as_str).unwrap_or(std::env::consts::OS).to_string(),
        display_server: caps.get("display_server").and_then(Value::as_str).unwrap_or("unknown").to_string(),
        screen_capture_supported: caps.get("screen_capture").and_then(Value::as_bool).unwrap_or(false),
        mouse_control_supported: caps.get("mouse_control").and_then(Value::as_bool).unwrap_or(false),
        keyboard_control_supported: caps.get("keyboard_control").and_then(Value::as_bool).unwrap_or(false),
        unsupported_reasons,
        provider: provider.get("provider").and_then(Value::as_str).unwrap_or("ollama").to_string(),
        model: provider.get("model").and_then(Value::as_str).unwrap_or("").to_string(),
        local_only: provider.get("local_only").and_then(Value::as_bool).unwrap_or(true),
        mic_streaming: voice.get("mic_streaming").and_then(Value::as_bool).unwrap_or(false),
        hud_exclusion_active: status.get("hud_exclusion_active").and_then(Value::as_bool).unwrap_or(false),
        active_agent: safety.get("active_owner").and_then(Value::as_str).map(str::to_string),
        active_action: safety.get("last_reason").and_then(Value::as_str).map(str::to_string),
        active_window,
        connected_display: status
            .pointer("/last_frame/width")
            .zip(status.pointer("/last_frame/height"))
            .map(|(w, h)| format!("{}x{} primary", w, h)),
        preview_data_url: json.get("preview_data_url").and_then(Value::as_str).map(str::to_string),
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
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    val.get("windows")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|w| VisionWindowInfo {
                    id: w.get("id").map(|v| v.to_string()).unwrap_or_default(),
                    title: w.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                    app: w.get("app_name").or_else(|| w.get("process")).and_then(Value::as_str).unwrap_or("").to_string(),
                    width: w.pointer("/rect/width").and_then(Value::as_i64).unwrap_or(0) as i32,
                    height: w.pointer("/rect/height").and_then(Value::as_i64).unwrap_or(0) as i32,
                    focused: w.get("focused").and_then(Value::as_bool).unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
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

#[tauri::command]
async fn get_runtime_overview(state: tauri::State<'_, AppState>) -> Result<RuntimeOverview, String> {
    let home = alpha_home();
    let settings = load_stored_settings();
    let servers = load_servers();
    let providers = provider_statuses();
    let configured_providers_count = providers.iter().filter(|p| p.configured && !p.local).count();
    let alpha_bin = find_alpha_binary();
    let active_agent_count = count_dir_entries(&home.join("active_pids"));
    let streaming_session_count = count_dir_entries(&home.join("streaming_pids"));

    let mut sys = System::new();
    sys.refresh_memory();
    let total_gb = (sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0);
    let avail_gb = (sys.available_memory() as f64) / (1024.0 * 1024.0 * 1024.0);

    let managed = sidecar_alive(&state);
    let vision = fetch_vision_status_internal(&settings.vision_bind_addr, managed).await;

    let mut notes = Vec::new();
    if alpha_bin.is_none() {
        notes.push("`alpha` binary not detected on PATH; build it from source to dispatch headless prompts or start ALPHA VISION.".to_string());
    }
    let projects = load_projects();

    Ok(RuntimeOverview {
        connection: "connected".to_string(),
        alpha_home_exists: home.is_dir(),
        alpha_home_path: home.display().to_string(),
        alpha_binary_path: alpha_bin.map(|p| p.display().to_string()),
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
        path: dir.canonicalize().unwrap_or(dir).display().to_string().trim_start_matches(r"\\?\").to_string(),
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
    let clean_path = canon.display().to_string().trim_start_matches(r"\\?\").to_string();
    let derived_name = name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            canon
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Project".to_string())
        });

    let mut list = load_projects();
    if let Some(existing) = list.iter_mut().find(|p| p.path.eq_ignore_ascii_case(&clean_path)) {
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
                    status: if status.is_empty() { "M".to_string() } else { status },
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

    let mut top_entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.filter_map(Result::ok).take(120) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "node_modules" || name == "target" || name == ".git" {
                continue;
            }
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            top_entries.push(FileEntry {
                name: name.clone(),
                path: name,
                is_dir,
                size_bytes,
            });
        }
    }
    top_entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));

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
fn read_workspace_file(project_id: String, relative_path: String) -> Result<FileReadResult, String> {
    let project = find_project(&project_id)?;
    let root = PathBuf::from(&project.path)
        .canonicalize()
        .map_err(|e| format!("Workspace unavailable: {e}"))?;

    let rel = Path::new(&relative_path);
    if rel.is_absolute()
        || rel.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Access outside workspace is blocked.".to_string());
    }

    if is_sensitive_path(&relative_path) {
        return Ok(FileReadResult {
            path: relative_path,
            content: "[Redacted: sensitive file contents are never displayed in the desktop UI.]".to_string(),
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

    let bytes = fs::read(&target).map_err(|e| format!("Could not read file: {e}"))?;
    const MAX_BYTES: usize = 128 * 1024;
    let truncated = bytes.len() > MAX_BYTES;
    let slice = if truncated { &bytes[..MAX_BYTES] } else { &bytes[..] };
    let content = String::from_utf8_lossy(slice).to_string();

    Ok(FileReadResult {
        path: relative_path,
        content,
        truncated,
        redacted: false,
    })
}

fn run_shell_in_dir(dir: &Path, command_str: &str) -> Result<TestRunResult, String> {
    let start = Instant::now();
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-Command", command_str]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command_str]);
        c
    };
    cmd.current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("Failed to start command: {e}"))?;
    let duration_ms = start.elapsed().as_millis() as u64;
    let exit_code = out.status.code().unwrap_or(-1);
    let clamp = |b: &[u8]| -> String {
        let s = String::from_utf8_lossy(b);
        s.chars().take(24_000).collect()
    };
    Ok(TestRunResult {
        command: command_str.to_string(),
        exit_code,
        passed: exit_code == 0,
        duration_ms,
        stdout: clamp(&out.stdout),
        stderr: clamp(&out.stderr),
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
        format!("Checks {}: {}", if result.passed { "passed" } else { "failed" }, chosen),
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

#[tauri::command]
fn submit_prompt(
    state: tauri::State<'_, AppState>,
    submission: PromptSubmission,
) -> Result<PromptSubmitResult, String> {
    if submission.prompt.trim().is_empty() {
        return Err("Prompt cannot be empty.".to_string());
    }
    let Some(alpha_bin) = find_alpha_binary() else {
        return Ok(PromptSubmitResult {
            accepted: false,
            mode: submission.mode,
            message: "No compiled `alpha` binary was found on PATH. Build it with `cargo build --release --bin alpha` or run `alpha` in a shell.".to_string(),
            task_id: None,
            exit_code: None,
            output_preview: None,
        });
    };

    let mut cmd = Command::new(alpha_bin);
    cmd.args(["run", "--no-update"]);
    if let Some(model) = submission.model.filter(|m| !m.trim().is_empty()) {
        cmd.args(["--model", &model]);
    }
    let project_name = if let Some(pid) = submission.project_id.as_deref() {
        if let Ok(p) = find_project(pid) {
            cmd.current_dir(&p.path);
            Some(p.name)
        } else {
            None
        }
    } else {
        None
    };
    let final_prompt = if submission.attachments.is_empty() {
        submission.prompt.clone()
    } else {
        format!(
            "{}\n\nAttached files: {}",
            submission.prompt,
            submission.attachments.join(", ")
        )
    };
    cmd.arg(&final_prompt);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.spawn() {
        Ok(child) => {
            let task_id = format!("pid-{}", child.id());
            {
                let mut tasks = state.running_tasks.lock().unwrap_or_else(|e| e.into_inner());
                tasks.insert(task_id.clone(), child);
            }
            append_activity(
                "task_assigned",
                "Submitted prompt to ALPHA CODE",
                submission.prompt.chars().take(120).collect::<String>(),
                project_name,
                Some("alpha-cli".to_string()),
                "info",
            );
            Ok(PromptSubmitResult {
                accepted: true,
                mode: submission.mode,
                message: format!("Started local task ({task_id}). Track progress in Activity or Agents."),
                task_id: Some(task_id),
                exit_code: None,
                output_preview: None,
            })
        }
        Err(e) => Err(format!("Failed to launch `alpha run`: {e}")),
    }
}

#[tauri::command]
fn stop_submitted_task(state: tauri::State<'_, AppState>, task_id: String) -> Result<ActionReply, String> {
    let mut tasks = state.running_tasks.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut child) = tasks.remove(task_id.trim()) else {
        return Ok(ActionReply {
            ok: false,
            message: format!("Task {task_id} is not running or was not started in this desktop session."),
        });
    };
    match child.try_wait() {
        Ok(Some(status)) => Ok(ActionReply {
            ok: false,
            message: format!("Task {task_id} already exited (status: {status})."),
        }),
        Ok(None) => {
            child
                .kill()
                .map_err(|e| format!("Failed to stop task {task_id}: {e}"))?;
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

#[tauri::command]
fn get_agents_snapshot() -> Result<AgentsSnapshot, String> {
    let swarm_dir = alpha_home().join("state/swarm");
    let mut agents = Vec::new();
    let mut tasks = Vec::new();
    let mut swarms_loaded = 0usize;

    if let Ok(rd) = fs::read_dir(&swarm_dir) {
        for entry in rd.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            swarms_loaded += 1;
            let swarm_id = val
                .get("swarm_id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().to_string());

            if let Some(members) = val.get("members").and_then(Value::as_object) {
                for (mid, m) in members {
                    let raw_status = m.get("status").and_then(Value::as_str).unwrap_or("idle").to_lowercase();
                    let status = match raw_status.as_str() {
                        "running" | "active" | "working" => "working",
                        "paused" => "paused",
                        "reviewing" | "waiting_approval" => "waiting_approval",
                        "completed" | "done" => "completed",
                        "failed" | "crashed" => "failed",
                        "stopped" | "closed" | "disconnected" => "stopped",
                        _ => "idle",
                    };
                    agents.push(AgentRecord {
                        id: mid.clone(),
                        swarm_id: swarm_id.clone(),
                        label: m.get("friendly_name").or_else(|| m.get("label")).and_then(Value::as_str).unwrap_or(mid).to_string(),
                        role: m.get("role").and_then(Value::as_str).unwrap_or("worker").to_string(),
                        assigned_task: m.get("task_label").and_then(Value::as_str).map(str::to_string),
                        status: status.to_string(),
                        progress_pct: None,
                        provider: m.get("provider").and_then(Value::as_str).map(str::to_string),
                        context_tokens: m.pointer("/runtime/context_tokens").and_then(Value::as_u64),
                        output_tokens: m.pointer("/runtime/output_tokens").and_then(Value::as_u64),
                        heartbeat_age_secs: m.get("status_age_secs").and_then(Value::as_u64),
                        blocked_by: Vec::new(),
                        output_tail: m.get("output_tail").and_then(Value::as_str).map(str::to_string),
                    });
                }
            }

            if let Some(items) = val.pointer("/plan/items").and_then(Value::as_array) {
                for it in items {
                    tasks.push(PlanTaskNode {
                        id: it.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                        swarm_id: swarm_id.clone(),
                        content: it.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
                        status: it.get("status").and_then(Value::as_str).unwrap_or("pending").to_string(),
                        priority: it.get("priority").and_then(Value::as_str).unwrap_or("medium").to_string(),
                        assigned_to: it.get("assigned_to").and_then(Value::as_str).map(str::to_string),
                        blocked_by: it
                            .get("blocked_by")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                            .unwrap_or_default(),
                    });
                }
            }
        }
    }

    Ok(AgentsSnapshot {
        connection: "connected".to_string(),
        agents,
        tasks,
        swarms_loaded,
        raw_events_count: read_json_vec::<ActivityEvent>(&activity_path()).len(),
    })
}

#[tauri::command]
fn control_agent(agent_id: String, action: String, note: Option<String>) -> Result<ActionReply, String> {
    append_activity(
        "system",
        format!("Agent control requested ({action})"),
        note.unwrap_or_else(|| format!("Target: {agent_id}")),
        None,
        Some(agent_id),
        "warning",
    );
    Ok(ActionReply {
        ok: false,
        message: "Live daemon control IPC is not yet wired to this standalone desktop shell. Use `alpha` TUI or CLI to interrupt running swarm members.".to_string(),
    })
}

#[tauri::command]
async fn get_vision_status(state: tauri::State<'_, AppState>) -> Result<VisionStatus, String> {
    let settings = load_stored_settings();
    let managed = sidecar_alive(&state);
    Ok(fetch_vision_status_internal(&settings.vision_bind_addr, managed).await)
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
            let mut cmd = Command::new(alpha_bin);
            cmd.args(["vision", "ui", "--bind", &bind]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let child = cmd
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Could not start alpha vision ui: {e}"))?;
            {
                let mut guard = state.vision_sidecar.lock().unwrap_or_else(|e| e.into_inner());
                *guard = Some(child);
            }
            tokio::time::sleep(Duration::from_millis(650)).await;
        }
        append_activity("visual_verification", "Started ALPHA VISION session", format!("Listening on {bind}"), None, Some("alpha-vision".to_string()), "info");
        return Ok(fetch_vision_status_internal(&bind, sidecar_alive(&state)).await);
    }

    let endpoint = match action.as_str() {
        "observe" => "/api/observe",
        "pause" => "/api/pause",
        "resume" => "/api/resume",
        "stop" => "/api/stop",
        "reset" => "/api/reset",
        _ => return Err(format!("Unsupported vision action: {action}")),
    };
    let client = build_http_client()?;
    let resp = client
        .post(format!("http://{bind}{endpoint}"))
        .json(&payload.unwrap_or_else(|| json!({})))
        .send()
        .await
        .map_err(|e| format!("ALPHA VISION unreachable: {e}"))?;
    if !resp.status().is_success() {
        let txt = resp.text().await.unwrap_or_default();
        return Err(format!("Vision error: {txt}"));
    }
    append_activity(
        "visual_verification",
        format!("Vision action: {action}"),
        format!("Sent to {bind}{endpoint}"),
        None,
        Some("alpha-vision".to_string()),
        if action == "stop" { "warning" } else { "info" },
    );
    Ok(fetch_vision_status_internal(&bind, sidecar_alive(&state)).await)
}

#[tauri::command]
async fn vision_confirm(
    state: tauri::State<'_, AppState>,
    ticket_id: u64,
    approve: bool,
) -> Result<VisionStatus, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client()?;
    let endpoint = if approve { "/api/confirm" } else { "/api/deny" };
    let body = if approve { json!({ "ticket_id": ticket_id }) } else { json!({}) };
    client
        .post(format!("http://{bind}{endpoint}"))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Vision approval failed: {e}"))?;
    Ok(fetch_vision_status_internal(&bind, sidecar_alive(&state)).await)
}

#[tauri::command]
async fn vision_set_mic(
    state: tauri::State<'_, AppState>,
    active: bool,
) -> Result<VisionStatus, String> {
    let bind = load_stored_settings().vision_bind_addr;
    let client = build_http_client()?;
    client
        .post(format!("http://{bind}/api/voice"))
        .json(&json!({ "mic_streaming": active }))
        .send()
        .await
        .map_err(|e| format!("Vision mic update failed: {e}"))?;
    Ok(fetch_vision_status_internal(&bind, sidecar_alive(&state)).await)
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

fn read_mcp_summaries() -> Vec<McpServerSummary> {
    let raw = match fs::read_to_string(mcp_config_path()) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let val: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let Some(map) = val.get("mcpServers").and_then(Value::as_object) else {
        return Vec::new();
    };
    map.iter()
        .map(|(name, cfg)| {
            let has_url = cfg.get("url").and_then(Value::as_str).is_some();
            let transport = cfg
                .get("type")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| if has_url { "http".to_string() } else { "stdio".to_string() });
            let target_label = cfg
                .get("url")
                .or_else(|| cfg.get("command"))
                .and_then(Value::as_str)
                .unwrap_or("configured")
                .to_string();
            let has_auth_header = cfg
                .get("headers")
                .and_then(Value::as_object)
                .map(|h| !h.is_empty())
                .unwrap_or(false);
            McpServerSummary {
                name: name.clone(),
                transport,
                target_label,
                has_auth_header,
                enabled: true,
            }
        })
        .collect()
}

fn build_app_settings() -> AppSettings {
    let s = load_stored_settings();
    AppSettings {
        theme: s.theme,
        default_provider: s.default_provider,
        default_model: s.default_model,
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
        mcp_servers: read_mcp_summaries(),
        config_path: alpha_home().join("config.toml").display().to_string(),
        mcp_config_path: mcp_config_path().display().to_string(),
    }
}

#[tauri::command]
fn get_settings() -> Result<AppSettings, String> {
    Ok(build_app_settings())
}

#[tauri::command]
fn save_settings(input: SaveSettingsInput) -> Result<AppSettings, String> {
    let mut s = load_stored_settings();
    if let Some(v) = input.theme {
        s.theme = v;
    }
    if let Some(v) = input.default_provider {
        s.default_provider = v;
    }
    if let Some(v) = input.default_model {
        s.default_model = v;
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
    Ok(build_app_settings())
}

#[tauri::command]
fn save_provider_key(provider_id: String, api_key: String) -> Result<ActionReply, String> {
    let env_name = match provider_id.as_str() {
        "anthropic" => "ANTHROPIC_API_KEY",
        "openai" => "OPENAI_API_KEY",
        "gemini" => "GEMINI_API_KEY",
        "openrouter" => "OPENROUTER_API_KEY",
        "deepseek" => "DEEPSEEK_API_KEY",
        other => return Err(format!("Unsupported provider: {other}")),
    };
    let clean = api_key.trim();
    if clean.is_empty() || clean.contains('\n') || clean.contains('\r') {
        return Err("Invalid API key format.".to_string());
    }
    let path = secrets_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut lines: Vec<String> = fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim_start().starts_with(&format!("{env_name}=")))
        .map(str::to_string)
        .collect();
    lines.push(format!("{env_name}={clean}"));
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    append_activity(
        "system",
        format!("Updated credential for {provider_id}"),
        "Stored locally (write-only; never echoed to UI).",
        None,
        None,
        "success",
    );
    Ok(ActionReply {
        ok: true,
        message: format!("Stored {env_name} locally in write-only storage."),
    })
}

#[tauri::command]
fn add_mcp_server(name: String, transport: String, target: String) -> Result<AppSettings, String> {
    let path = mcp_config_path();
    let mut val: Value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({ "mcpServers": {} }));
    if !val.get("mcpServers").map(Value::is_object).unwrap_or(false) {
        val["mcpServers"] = json!({});
    }
    let entry = if transport == "http" || transport == "sse" {
        json!({ "type": transport, "url": target.trim() })
    } else {
        let mut parts = target.split_whitespace();
        let cmd = parts.next().unwrap_or("");
        let args: Vec<&str> = parts.collect();
        json!({ "command": cmd, "args": args })
    };
    val["mcpServers"][name.trim()] = entry;
    write_json_atomic(&path, &val)?;
    Ok(build_app_settings())
}

#[tauri::command]
fn remove_mcp_server(name: String) -> Result<AppSettings, String> {
    let path = mcp_config_path();
    let mut val: Value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({ "mcpServers": {} }));
    if let Some(map) = val.get_mut("mcpServers").and_then(Value::as_object_mut) {
        map.remove(name.trim());
    }
    write_json_atomic(&path, &val)?;
    Ok(build_app_settings())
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
        Command::new("cmd")
            .args(["/C", "start", "powershell", "-NoExit", "-WorkingDirectory", &project.path])
            .spawn()
            .map_err(|e| e.to_string())?;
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

#[tauri::command]
fn start_daemon() -> Result<ActionReply, String> {
    let Some(alpha_bin) = find_alpha_binary() else {
        return Ok(ActionReply {
            ok: false,
            message: "No compiled `alpha` binary found on PATH. Run `cargo build --release --bin alpha` first.".to_string(),
        });
    };
    let mut cmd = Command::new(alpha_bin);
    cmd.arg("serve").stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map_err(|e| format!("Failed to spawn alpha serve: {e}"))?;
    Ok(ActionReply {
        ok: true,
        message: "Started `alpha serve` in the background.".to_string(),
    })
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_runtime_overview,
            list_projects,
            create_project,
            import_project,
            update_project_flags,
            remove_project,
            get_workspace_snapshot,
            read_workspace_file,
            run_project_tests,
            run_workspace_command,
            submit_prompt,
            stop_submitted_task,
            get_agents_snapshot,
            control_agent,
            get_vision_status,
            vision_action,
            vision_confirm,
            vision_set_mic,
            list_activity,
            clear_activity,
            open_project_folder,
            get_settings,
            save_settings,
            save_provider_key,
            add_mcp_server,
            remove_mcp_server,
            launch_terminal_in_project,
            start_daemon,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ALPHA CODE Desktop");
}
