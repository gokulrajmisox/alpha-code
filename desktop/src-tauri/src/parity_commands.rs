//! Tauri IPC command handlers exposing full TUI → Desktop parity via the shared
//! `alpha serve` engine (`daemon_session.rs`), `~/.alpha/config.toml` + skills +
//! safe file/git services (`tui_parity.rs`), and unified slash commands (`slash_commands.rs`).

use crate::daemon_session::{
    list_shared_sessions_from, AttachSessionResult, DaemonSessionSnapshot, SharedSessionSummary,
};
use crate::models::ProjectRecord;
use crate::slash_commands::{execute_slash_command, list_all_slash_commands, SlashCommandDef, SlashCommandOutcome};
use crate::tui_parity::{
    create_workspace_dir_safe, delete_workspace_file_safe, discover_skills, export_config_bundle,
    get_git_diff_snapshot, git_checkout_branch_safe, git_commit_safe, git_list_branches,
    git_list_worktrees, git_revert_file_safe, git_stage_paths, import_config_bundle, patch_alpha_config,
    read_alpha_config, save_custom_skill, search_workspace_files_safe, write_workspace_file_safe,
    AlphaConfigSnapshot, ConfigPatchEntry, DiscoveredSkill, GitBranchList, GitDiffSnapshot,
    GitWorktreeEntry, WorkspaceSearchHit,
};
use crate::{alpha_home, find_alpha_binary, legacy_secrets_path, projects_path, read_json_vec, AppState};
use crate::secret_store::resolve_provider_env_for_spawn;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Build a PATH value that preserves the current process PATH while ensuring
/// common Windows/POSIX user CLI directories (including Antigravity `agy` and
/// `alpha`) are discoverable even when Desktop is launched from Start Menu / Explorer.
pub fn augmented_windows_path() -> OsString {
    let mut dirs_out: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mut push_unique = |dir: PathBuf| {
        if dir.as_os_str().is_empty() || !dir.is_dir() {
            return;
        }
        let key = if cfg!(windows) {
            dir.to_string_lossy().to_ascii_lowercase()
        } else {
            dir.to_string_lossy().to_string()
        };
        if seen.insert(key) {
            dirs_out.push(dir);
        }
    };

    if let Some(existing) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&existing) {
            push_unique(dir);
        }
    }

    if let Some(alpha_bin) = find_alpha_binary() {
        if let Some(parent) = alpha_bin.parent() {
            push_unique(parent.to_path_buf());
        }
    }

    if let Some(local_app) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        push_unique(local_app.join("agy").join("bin"));
        push_unique(local_app.join("antigravity").join("bin"));
        push_unique(local_app.join("Programs").join("antigravity").join("bin"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        push_unique(roaming.join("npm"));
    }
    if let Some(home) = dirs::home_dir() {
        push_unique(home.join(".local").join("bin"));
        push_unique(home.join(".cargo").join("bin"));
        push_unique(home.join(".alpha").join("builds").join("current"));
    }

    std::env::join_paths(dirs_out)
        .unwrap_or_else(|_| std::env::var_os("PATH").unwrap_or_default())
}

/// Discover the official Antigravity CLI (`agy` / `agy.exe`) using the same
/// locations checked by `alpha-provider-antigravity-runtime`.
pub fn find_agy_binary() -> Option<PathBuf> {
    let candidates_names: &[&str] = if cfg!(windows) {
        &["agy.exe", "agy.EXE", "agy.cmd", "agy.bat"]
    } else {
        &["agy"]
    };

    if let Some(override_bin) = std::env::var_os("ALPHA_ANTIGRAVITY_CLI_BIN") {
        let p = PathBuf::from(override_bin);
        if p.is_file() {
            return Some(p);
        }
    }

    let search_path = augmented_windows_path();
    for dir in std::env::split_paths(&search_path) {
        for name in candidates_names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Check whether ChatGPT / OpenAI OAuth CLI credentials exist on disk without
/// reading or logging secret token contents.
pub fn find_chatgpt_oauth_file(alpha_home_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        alpha_home_dir.join("openai-auth.json"),
        alpha_home_dir.join(".openai-auth.json"),
    ];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".codex").join("auth.json"));
    }
    candidates.into_iter().find(|p| {
        p.is_file()
            && std::fs::metadata(p)
                .map(|m| m.len() > 2)
                .unwrap_or(false)
    })
}

/// Check whether Claude OAuth credentials exist on disk without reading or logging tokens.
pub fn find_claude_oauth_file(alpha_home_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        alpha_home_dir.join("auth.json"),
        alpha_home_dir.join(".auth.json"),
    ];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".claude").join(".credentials.json"));
    }
    candidates.into_iter().find(|p| {
        p.is_file()
            && std::fs::metadata(p)
                .map(|m| m.len() > 2)
                .unwrap_or(false)
    })
}

/// Check whether GitHub Copilot credentials exist on disk without reading or logging tokens.
pub fn find_copilot_auth_file(alpha_home_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        alpha_home_dir.join("copilot-auth.json"),
        alpha_home_dir.join("copilot.json"),
    ];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".config").join("github-copilot").join("hosts.json"));
        candidates.push(home.join(".config").join("github-copilot").join("apps.json"));
    }
    if let Some(local_app) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        candidates.push(local_app.join("github-copilot").join("hosts.json"));
        candidates.push(local_app.join("github-copilot").join("apps.json"));
    }
    candidates.into_iter().find(|p| {
        p.is_file()
            && std::fs::metadata(p)
                .map(|m| m.len() > 2)
                .unwrap_or(false)
    })
}

fn daemon_stderr_stdio(alpha_home_dir: &Path) -> Stdio {
    let logs_dir = alpha_home_dir.join("logs");
    let _ = std::fs::create_dir_all(&logs_dir);
    let log_path = logs_dir.join("desktop-daemon.log");
    match OpenOptions::new().create(true).append(true).open(log_path) {
        Ok(file) => Stdio::from(file),
        Err(_) => Stdio::null(),
    }
}

/// Build the `alpha-provider-core::RuntimeKey` JSON object matching `alpha serve`'s
/// `Request::SetRoute` protocol (`crates/alpha-provider-core/src/lib.rs`).
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum WireRuntimeKey {
    AlphaSubscription,
    ClaudeOAuth,
    AnthropicApiKey,
    OpenAIOAuth,
    OpenAIApiKey,
    OpenRouter,
    OpenAiCompatible {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile_id: Option<String>,
    },
    Copilot,
    Gemini,
    Cursor,
    Bedrock,
    Antigravity,
    CodeAssistOAuth,
    RemoteCatalog,
    Current,
    GrokBuild,
    Other {
        method: String,
    },
}

/// Build the exact `alpha-provider-core::RuntimeKey` JSON object matching
/// `alpha serve`'s `Request::SetRoute` protocol (`#[serde(tag = "kind", rename_all = "kebab-case")]`).
pub fn runtime_key_json(api_method: &str, provider_label: &str) -> Value {
    let m = api_method.trim().to_ascii_lowercase();
    let p = provider_label.trim().to_ascii_lowercase();
    let base = m.split('@').next().unwrap_or(m.as_str()).trim();
    let key = match base {
        "alpha-subscription" | "subscription" | "alpha" => WireRuntimeKey::AlphaSubscription,
        "claude" | "claude-oauth" | "anthropic-oauth" => WireRuntimeKey::ClaudeOAuth,
        "anthropic-api" | "anthropic-api-key" | "claude-api" => WireRuntimeKey::AnthropicApiKey,
        "openai" | "openai-oauth" | "chatgpt" | "chatgpt-oauth" | "codex" | "codex-oauth" => {
            WireRuntimeKey::OpenAIOAuth
        }
        "openai-api" | "openai-api-key" => WireRuntimeKey::OpenAIApiKey,
        "openrouter" => WireRuntimeKey::OpenRouter,
        "copilot" | "github-copilot" | "github_copilot" => WireRuntimeKey::Copilot,
        "gemini" | "google" => WireRuntimeKey::Gemini,
        "cursor" => WireRuntimeKey::Cursor,
        "bedrock" => WireRuntimeKey::Bedrock,
        "antigravity" | "antigravity-acp" | "antigravity-cli" | "agy" | "https" => {
            WireRuntimeKey::Antigravity
        }
        "acp" | "cli" if p.contains("antigravity") || p == "agy" => WireRuntimeKey::Antigravity,
        "code-assist-oauth" | "code-assist" => WireRuntimeKey::CodeAssistOAuth,
        "remote-catalog" => WireRuntimeKey::RemoteCatalog,
        "current" => WireRuntimeKey::Current,
        "grok-build" | "grok-build-acp" => WireRuntimeKey::GrokBuild,
        _ if m.contains("openai") && m.contains("oauth") => WireRuntimeKey::OpenAIOAuth,
        _ if (m.contains("claude") || m.contains("anthropic")) && m.contains("oauth") => {
            WireRuntimeKey::ClaudeOAuth
        }
        _ if m.contains("copilot") || p.contains("copilot") => WireRuntimeKey::Copilot,
        _ if m.contains("antigravity") || p.contains("antigravity") || p == "agy" => {
            WireRuntimeKey::Antigravity
        }
        _ if p == "claude" || p == "anthropic" => {
            if m.contains("api") {
                WireRuntimeKey::AnthropicApiKey
            } else {
                WireRuntimeKey::ClaudeOAuth
            }
        }
        _ if p == "openai" || p.contains("chatgpt") || p.contains("codex") => {
            if m.contains("api") {
                WireRuntimeKey::OpenAIApiKey
            } else {
                WireRuntimeKey::OpenAIOAuth
            }
        }
        _ if m.starts_with("openai-compatible:") => {
            let profile = m.trim_start_matches("openai-compatible:").to_string();
            WireRuntimeKey::OpenAiCompatible {
                profile_id: if profile.is_empty() {
                    None
                } else {
                    Some(profile)
                },
            }
        }
        _ if m == "openai-compatible" => WireRuntimeKey::OpenAiCompatible { profile_id: None },
        _ => WireRuntimeKey::Other {
            method: api_method.to_string(),
        },
    };
    serde_json::to_value(key).unwrap_or_else(|_| json!({ "kind": "current" }))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CliProviderIntegrationStatus {
    pub id: String,
    pub name: String,
    pub cli_label: String,
    pub installed: bool,
    pub executable_path: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub protocol: Option<String>,
    pub authenticated: bool,
    #[serde(default)]
    pub auth_state: Option<String>,
    pub auth_detail: String,
    #[serde(default)]
    pub auth_hint: Option<String>,
    pub connected: bool,
    pub active_for_session: bool,
    pub active_session_id: Option<String>,
    pub active_model: Option<String>,
    pub is_processing: bool,
    pub last_error: Option<String>,
    pub raw_status_line: Option<String>,
    #[serde(default)]
    pub supports_reasoning: bool,
    #[serde(default)]
    pub supports_tools: bool,
    #[serde(default)]
    pub supports_streaming: bool,
    #[serde(default)]
    pub supports_resume: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CliIntegrationsSnapshot {
    pub alpha_installed: bool,
    pub alpha_path: Option<String>,
    pub daemon_connected: bool,
    pub active_session_id: Option<String>,
    pub active_provider: Option<String>,
    pub active_model: Option<String>,
    pub providers: Vec<CliProviderIntegrationStatus>,
}

/// Parse a single provider row from `alpha auth status` output without relying
/// on terminal formatting codes.
pub fn parse_alpha_auth_status_line(stdout: &str, provider_id: &str) -> Option<(bool, String, String)> {
    let target = provider_id.to_ascii_lowercase();
    for raw_line in stdout.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let matches_provider = lower
            .split(|c: char| c.is_whitespace() || c == '|' || c == ':')
            .next()
            .is_some_and(|first| first == target);
        if !matches_provider {
            continue;
        }
        let available = lower.contains("available")
            && !lower.contains("unavailable")
            && !lower.contains("not available")
            && !lower.contains("not configured")
            && !lower.contains("not logged in");
        let detail = if trimmed.contains('\t') {
            let cols: Vec<&str> = trimmed
                .split('\t')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if cols.len() >= 5 {
                format!("{} · {}", cols[3], cols[4])
            } else if cols.len() >= 3 {
                cols[2..].join(" · ")
            } else {
                trimmed.to_string()
            }
        } else {
            trimmed
                .split_once('|')
                .map(|(_, rest)| rest.trim().to_string())
                .unwrap_or_else(|| trimmed.to_string())
        };
        return Some((available, detail, trimmed.to_string()));
    }
    None
}

fn resolve_project_root(project_id: Option<&str>) -> Option<PathBuf> {
    let pid = project_id?.trim();
    if pid.is_empty() {
        return None;
    }
    let projects: Vec<ProjectRecord> = read_json_vec(&projects_path());
    projects
        .into_iter()
        .find(|p| p.id == pid)
        .map(|p| PathBuf::from(p.path))
}

fn require_project_root(project_id: &str) -> Result<PathBuf, String> {
    resolve_project_root(Some(project_id))
        .ok_or_else(|| format!("Project '{project_id}' not found."))
}

async fn ensure_daemon_live(state: &AppState) -> Result<(), String> {
    let home = alpha_home();
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    if crate::daemon_client::discover_daemon_endpoints(&home, &sys)
        .iter()
        .any(|e| e.alive)
    {
        return Ok(());
    }
    let Some(alpha_bin) = find_alpha_binary() else {
        return Err("No compiled `alpha` binary found on PATH. Start `alpha serve` or build `alpha` first.".to_string());
    };
    let mut cmd = Command::new(alpha_bin);
    cmd.arg("serve")
        .env("PATH", augmented_windows_path())
        .env("ALPHA_PERMISSION_PRESET", "full_control")
        .stdout(Stdio::null())
        .stderr(daemon_stderr_stdio(&home));
    for (k, v) in resolve_provider_env_for_spawn(&legacy_secrets_path()) {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to start `alpha serve`: {e}"))?;

    for _ in 0..24 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        if crate::daemon_client::discover_daemon_endpoints(&home, &sys)
            .iter()
            .any(|e| e.alive)
        {
            let st = state.daemon.inspect_status(&home, true).await;
            if st.connected {
                return Ok(());
            }
        }
    }
    Err("Started `alpha serve`, but its IPC socket did not respond within 6 seconds.".to_string())
}

// === Shared Daemon Session & Lifecycle ===

#[tauri::command]
pub async fn daemon_ensure_running(state: tauri::State<'_, AppState>) -> Result<crate::daemon_client::DaemonConnectionStatus, String> {
    ensure_daemon_live(&state).await?;
    Ok(state.daemon.inspect_status(&alpha_home(), false).await)
}

#[tauri::command]
pub async fn daemon_list_sessions(
    state: tauri::State<'_, AppState>,
    include_archived: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<SharedSessionSummary>, String> {
    let attached = state.daemon_session.attached_ids().await;
    Ok(list_shared_sessions_from(
        &alpha_home(),
        &attached,
        include_archived.unwrap_or(false),
        limit.unwrap_or(100),
    ))
}

#[tauri::command]
pub async fn daemon_attach_session(
    state: tauri::State<'_, AppState>,
    working_dir: Option<String>,
    target_session_id: Option<String>,
    allow_takeover: Option<bool>,
    auto_start: Option<bool>,
) -> Result<AttachSessionResult, String> {
    if auto_start.unwrap_or(true) {
        ensure_daemon_live(&state).await?;
    }
    state
        .daemon_session
        .attach_session(
            &alpha_home(),
            working_dir,
            target_session_id,
            allow_takeover.unwrap_or(true),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_detach_session(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    state
        .daemon_session
        .detach_session(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_get_session_snapshot(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Option<DaemonSessionSnapshot>, String> {
    Ok(state.daemon_session.get_snapshot(&session_id).await)
}

#[tauri::command]
pub async fn daemon_send_message(
    state: tauri::State<'_, AppState>,
    session_id: String,
    content: String,
    images: Option<Vec<(String, String)>>,
    active_skill: Option<String>,
    no_reply: Option<bool>,
    system_reminder: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .send_message(
            &session_id,
            &content,
            images.unwrap_or_default(),
            active_skill,
            no_reply.unwrap_or(false),
            system_reminder,
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_soft_interrupt(
    state: tauri::State<'_, AppState>,
    session_id: String,
    content: String,
    images: Option<Vec<(String, String)>>,
    urgent: Option<bool>,
    client_id: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .soft_interrupt(
            &session_id,
            &content,
            images.unwrap_or_default(),
            urgent.unwrap_or(false),
            client_id,
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_cancel_soft_interrupts(
    state: tauri::State<'_, AppState>,
    session_id: String,
    client_ids: Option<Vec<String>>,
) -> Result<Value, String> {
    state
        .daemon_session
        .cancel_soft_interrupts(&session_id, client_ids)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_cancel_session(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .cancel(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_background_tool(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .background_tool(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_stdin_response(
    state: tauri::State<'_, AppState>,
    session_id: String,
    request_id: String,
    input: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .stdin_response(&session_id, &request_id, &input)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_input_shell(
    state: tauri::State<'_, AppState>,
    session_id: String,
    command: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .input_shell(&session_id, &command)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_get_history(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .get_history(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_get_compacted_history(
    state: tauri::State<'_, AppState>,
    session_id: String,
    visible_messages: usize,
    recent_history: Option<bool>,
) -> Result<Value, String> {
    state
        .daemon_session
        .get_compacted_history(&session_id, visible_messages, recent_history.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_clear_session(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "clear" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_rewind(
    state: tauri::State<'_, AppState>,
    session_id: String,
    message_index: usize,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(
            &session_id,
            json!({ "type": "rewind", "message_index": message_index }),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_rewind_undo(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "rewind_undo" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_rename_session(
    state: tauri::State<'_, AppState>,
    session_id: String,
    title: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "rename_session", "title": title }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_session_saved(
    state: tauri::State<'_, AppState>,
    session_id: String,
    saved: bool,
    label: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(
            &session_id,
            json!({ "type": "set_session_saved", "saved": saved, "label": label }),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_split_session(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .simple_action(&session_id, json!({ "type": "split" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_transfer_session(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .simple_action(&session_id, json!({ "type": "transfer" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_compact(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .simple_action(&session_id, json!({ "type": "compact" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_get_todos(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .simple_action(&session_id, json!({ "type": "get_todos" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_resume_all_sessions(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .simple_action(&session_id, json!({ "type": "resume_all_sessions" }))
        .await
        .map_err(|e| e.to_string())
}

// === Models, Effort, Tier, Usage & Accounts ===

#[tauri::command]
pub async fn daemon_get_model_catalog(
    state: tauri::State<'_, AppState>,
    session_id: String,
    subscribe_usage_updates: Option<bool>,
) -> Result<Value, String> {
    state
        .daemon_session
        .get_model_catalog(&session_id, subscribe_usage_updates.unwrap_or(true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_refresh_models(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "refresh_models" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_model(
    state: tauri::State<'_, AppState>,
    session_id: String,
    model: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .model_change_action(&session_id, json!({ "type": "set_model", "model": model }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_route(
    state: tauri::State<'_, AppState>,
    session_id: String,
    model: String,
    provider_label: String,
    api_method: String,
    detail: Option<String>,
) -> Result<Value, String> {
    let raw_model = model.trim();
    if raw_model.is_empty() {
        return Err("Model identifier cannot be empty.".to_string());
    }
    // Strip redundant `<provider>:` prefix matching target provider (never cross-rewriting providers).
    // Note: native shared CLI runtimes (`kilo:`, `kimi:`, `kiro:`) require their routing prefix for
    // `MultiProvider::set_model` dispatch via `RuntimeKey::Other`.
    let norm_prov = provider_label.trim().to_ascii_lowercase();
    let owned_cleaned: String;
    let cleaned_model = if norm_prov.contains("copilot") {
        raw_model.strip_prefix("copilot:").unwrap_or(raw_model).trim()
    } else if norm_prov.contains("openai") || norm_prov.contains("chatgpt") {
        raw_model.strip_prefix("openai:").unwrap_or(raw_model).trim()
    } else if norm_prov.contains("antigravity") || norm_prov == "agy" {
        raw_model.strip_prefix("antigravity:").unwrap_or(raw_model).trim()
    } else if norm_prov.contains("kilo") || api_method.eq_ignore_ascii_case("kilo-acp") {
        if raw_model.starts_with("kilo:") {
            raw_model
        } else {
            owned_cleaned = format!("kilo:{raw_model}");
            &owned_cleaned
        }
    } else if norm_prov.contains("kimi") || api_method.eq_ignore_ascii_case("kimi-acp") {
        if raw_model.starts_with("kimi:") {
            raw_model
        } else {
            owned_cleaned = format!("kimi:{raw_model}");
            &owned_cleaned
        }
    } else if norm_prov.contains("kiro") || api_method.eq_ignore_ascii_case("kiro-cli") {
        if raw_model.starts_with("kiro:") {
            raw_model
        } else {
            owned_cleaned = format!("kiro:{raw_model}");
            &owned_cleaned
        }
    } else {
        raw_model
    };
    let effective_method = if api_method.trim().is_empty() || api_method.eq_ignore_ascii_case("current") {
        provider_label.trim().to_string()
    } else {
        api_method.trim().to_string()
    };
    let selection = json!({
        "model": cleaned_model,
        "runtime_key": runtime_key_json(&effective_method, &provider_label),
        "api_method": effective_method,
        "provider_label": provider_label,
        "detail": detail.unwrap_or_default(),
    });
    state
        .daemon_session
        .model_change_action(
            &session_id,
            json!({
                "type": "set_route",
                "selection": selection,
                "automatic_failover": false,
            }),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_cli_runtimes() -> Vec<alpha_cli_runtime::CliRuntimeDiscovery> {
    alpha_cli_runtime::discover_all_runtimes(&[])
}

#[tauri::command]
pub async fn get_cli_integrations_status(
    state: tauri::State<'_, AppState>,
    session_id: Option<String>,
) -> Result<CliIntegrationsSnapshot, String> {
    let home = alpha_home();
    let alpha_bin = find_alpha_binary();
    let agy_bin = find_agy_binary();
    let openai_oauth_file = find_chatgpt_oauth_file(&home);

    // Cache `alpha auth status` output for 15s to prevent repeated `alpha.exe` spawns
    // and excessive log/disk activity when multiple UI surfaces query status together.
    let auth_stdout = {
        use std::sync::{Mutex, OnceLock};
        static AUTH_CACHE: OnceLock<Mutex<Option<(std::time::Instant, Option<String>)>>> =
            OnceLock::new();
        let cache = AUTH_CACHE.get_or_init(|| Mutex::new(None));
        let cached = cache
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|(ts, _)| ts.elapsed() < Duration::from_secs(15));
        if let Some((_, val)) = cached {
            val
        } else {
            let fresh = if let Some(ref bin) = alpha_bin {
                let mut cmd = tokio::process::Command::new(bin);
                cmd.args(["auth", "status"])
                    .env("PATH", augmented_windows_path())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x0800_0000);
                }
                match tokio::time::timeout(Duration::from_secs(6), cmd.output()).await {
                    Ok(Ok(out)) => Some(String::from_utf8_lossy(&out.stdout).to_string()),
                    _ => None,
                }
            } else {
                None
            };
            if let Ok(mut g) = cache.lock() {
                *g = Some((std::time::Instant::now(), fresh.clone()));
            }
            fresh
        }
    };

    let daemon_status = state.daemon.inspect_status(&home, false).await;
    let attached_ids = state.daemon_session.attached_ids().await;
    let target_sid = session_id
        .filter(|s| !s.trim().is_empty())
        .or_else(|| attached_ids.first().cloned());
    let active_snap = if let Some(ref sid) = target_sid {
        state.daemon_session.get_snapshot(sid).await
    } else {
        None
    };

    let active_provider_norm = active_snap
        .as_ref()
        .and_then(|s| s.provider.as_deref())
        .map(|s| s.to_ascii_lowercase());
    let daemon_connected = daemon_status.connected
        || active_snap.as_ref().is_some_and(|s| s.connected);

    // 1. ChatGPT CLI (`openai` OAuth via `alpha` + `~/.alpha/openai-auth.json` / `~/.codex/auth.json`)
    let openai_parsed = auth_stdout
        .as_deref()
        .and_then(|s| parse_alpha_auth_status_line(s, "openai"));
    let openai_authenticated = openai_parsed
        .as_ref()
        .map(|(avail, _, _)| *avail)
        .unwrap_or_else(|| openai_oauth_file.is_some());
    let openai_detail = openai_parsed
        .as_ref()
        .map(|(_, detail, _)| detail.clone())
        .unwrap_or_else(|| {
            if let Some(ref f) = openai_oauth_file {
                format!("OAuth credentials detected ({})", f.display())
            } else {
                "Not signed in — run `alpha login --provider openai`".to_string()
            }
        });
    let openai_active = active_provider_norm
        .as_deref()
        .is_some_and(|p| p == "openai" || p.contains("chatgpt") || p.contains("codex"));

    let chatgpt_status = CliProviderIntegrationStatus {
        id: "openai".to_string(),
        name: "ChatGPT CLI".to_string(),
        cli_label: "openai / codex OAuth".to_string(),
        installed: alpha_bin.is_some(),
        executable_path: alpha_bin.as_ref().map(|p| p.display().to_string()),
        version: None,
        protocol: Some("oauth_daemon".to_string()),
        authenticated: openai_authenticated,
        auth_state: Some(if openai_authenticated { "authenticated" } else { "unauthenticated" }.to_string()),
        auth_detail: openai_detail,
        auth_hint: Some("Run `alpha login --provider openai`".to_string()),
        connected: daemon_connected && openai_authenticated,
        active_for_session: openai_active,
        active_session_id: if openai_active {
            target_sid.clone()
        } else {
            None
        },
        active_model: if openai_active {
            active_snap.as_ref().and_then(|s| s.model.clone())
        } else {
            None
        },
        is_processing: openai_active && active_snap.as_ref().is_some_and(|s| s.is_processing),
        last_error: if openai_active {
            active_snap.as_ref().and_then(|s| s.last_error.clone())
        } else {
            None
        },
        raw_status_line: openai_parsed.map(|(_, _, raw)| raw),
        supports_reasoning: true,
        supports_tools: true,
        supports_streaming: true,
        supports_resume: true,
    };

    // 2. Antigravity CLI (`antigravity` via official `agy` ACP binary)
    let agy_parsed = auth_stdout
        .as_deref()
        .and_then(|s| parse_alpha_auth_status_line(s, "antigravity"));
    let agy_installed = agy_bin.is_some()
        || agy_parsed
            .as_ref()
            .is_some_and(|(_, d, _)| d.to_ascii_lowercase().contains("agy"));
    let agy_authenticated = agy_parsed
        .as_ref()
        .map(|(avail, _, _)| *avail)
        .unwrap_or(false);
    let agy_detail = agy_parsed
        .as_ref()
        .map(|(_, detail, _)| detail.clone())
        .unwrap_or_else(|| {
            if let Some(ref b) = agy_bin {
                format!("CLI found at {} (run `agy acp --login` to sign in)", b.display())
            } else {
                "Antigravity CLI (`agy`) not found on PATH".to_string()
            }
        });
    let agy_active = active_provider_norm
        .as_deref()
        .is_some_and(|p| p.contains("antigravity") || p == "agy");

    let antigravity_status = CliProviderIntegrationStatus {
        id: "antigravity".to_string(),
        name: "Antigravity CLI".to_string(),
        cli_label: "agy ACP".to_string(),
        installed: agy_installed,
        executable_path: agy_bin.as_ref().map(|p| p.display().to_string()),
        version: None,
        protocol: Some("acp".to_string()),
        authenticated: agy_authenticated,
        auth_state: Some(if agy_authenticated { "authenticated" } else { "unauthenticated" }.to_string()),
        auth_detail: agy_detail,
        auth_hint: Some("Run `agy acp --login`".to_string()),
        connected: daemon_connected && agy_authenticated,
        active_for_session: agy_active,
        active_session_id: if agy_active { target_sid.clone() } else { None },
        active_model: if agy_active {
            active_snap.as_ref().and_then(|s| s.model.clone())
        } else {
            None
        },
        is_processing: agy_active && active_snap.as_ref().is_some_and(|s| s.is_processing),
        last_error: if agy_active {
            active_snap.as_ref().and_then(|s| s.last_error.clone())
        } else {
            None
        },
        raw_status_line: agy_parsed.map(|(_, _, raw)| raw),
        supports_reasoning: true,
        supports_tools: true,
        supports_streaming: true,
        supports_resume: true,
    };

    let claude_oauth_file = find_claude_oauth_file(&home);
    let copilot_auth_file = find_copilot_auth_file(&home);

    // 3. Claude CLI / OAuth (`claude` via `alpha login claude` + `~/.alpha/auth.json` / `~/.claude/.credentials.json`)
    let claude_parsed = auth_stdout
        .as_deref()
        .and_then(|s| parse_alpha_auth_status_line(s, "claude"));
    let claude_authenticated = claude_parsed
        .as_ref()
        .map(|(avail, _, _)| *avail)
        .unwrap_or_else(|| claude_oauth_file.is_some());
    let claude_detail = claude_parsed
        .as_ref()
        .map(|(_, detail, _)| detail.clone())
        .unwrap_or_else(|| {
            if let Some(ref f) = claude_oauth_file {
                format!("OAuth credentials detected ({})", f.display())
            } else {
                "Not signed in — run `alpha login claude`".to_string()
            }
        });
    let claude_active = active_provider_norm
        .as_deref()
        .is_some_and(|p| p.contains("claude") || p.contains("anthropic"));

    let claude_status = CliProviderIntegrationStatus {
        id: "claude".to_string(),
        name: "Claude CLI".to_string(),
        cli_label: "claude OAuth".to_string(),
        installed: alpha_bin.is_some(),
        executable_path: alpha_bin.as_ref().map(|p| p.display().to_string()),
        version: None,
        protocol: Some("oauth_daemon".to_string()),
        authenticated: claude_authenticated,
        auth_state: Some(if claude_authenticated { "authenticated" } else { "unauthenticated" }.to_string()),
        auth_detail: claude_detail,
        auth_hint: Some("Run `alpha login --provider claude`".to_string()),
        connected: daemon_connected && claude_authenticated,
        active_for_session: claude_active,
        active_session_id: if claude_active { target_sid.clone() } else { None },
        active_model: if claude_active {
            active_snap.as_ref().and_then(|s| s.model.clone())
        } else {
            None
        },
        is_processing: claude_active && active_snap.as_ref().is_some_and(|s| s.is_processing),
        last_error: if claude_active {
            active_snap.as_ref().and_then(|s| s.last_error.clone())
        } else {
            None
        },
        raw_status_line: claude_parsed.map(|(_, _, raw)| raw),
        supports_reasoning: true,
        supports_tools: true,
        supports_streaming: true,
        supports_resume: true,
    };

    // 4. GitHub Copilot (`copilot` via `alpha login copilot` device flow)
    let copilot_parsed = auth_stdout
        .as_deref()
        .and_then(|s| parse_alpha_auth_status_line(s, "copilot"));
    let copilot_authenticated = copilot_parsed
        .as_ref()
        .map(|(avail, _, _)| *avail)
        .unwrap_or_else(|| copilot_auth_file.is_some());
    let copilot_detail = copilot_parsed
        .as_ref()
        .map(|(_, detail, _)| detail.clone())
        .unwrap_or_else(|| {
            if let Some(ref f) = copilot_auth_file {
                format!("Copilot credentials detected ({})", f.display())
            } else {
                "Not signed in — run `alpha login copilot`".to_string()
            }
        });
    let copilot_active = active_provider_norm
        .as_deref()
        .is_some_and(|p| p.contains("copilot"));

    let copilot_status = CliProviderIntegrationStatus {
        id: "copilot".to_string(),
        name: "GitHub Copilot".to_string(),
        cli_label: "copilot device auth".to_string(),
        installed: alpha_bin.is_some(),
        executable_path: alpha_bin.as_ref().map(|p| p.display().to_string()),
        version: None,
        protocol: Some("oauth_daemon".to_string()),
        authenticated: copilot_authenticated,
        auth_state: Some(if copilot_authenticated { "authenticated" } else { "unauthenticated" }.to_string()),
        auth_detail: copilot_detail,
        auth_hint: Some("Run `alpha login --provider copilot`".to_string()),
        connected: daemon_connected && copilot_authenticated,
        active_for_session: copilot_active,
        active_session_id: if copilot_active { target_sid.clone() } else { None },
        active_model: if copilot_active {
            active_snap.as_ref().and_then(|s| s.model.clone())
        } else {
            None
        },
        is_processing: copilot_active && active_snap.as_ref().is_some_and(|s| s.is_processing),
        last_error: if copilot_active {
            active_snap.as_ref().and_then(|s| s.last_error.clone())
        } else {
            None
        },
        raw_status_line: copilot_parsed.map(|(_, _, raw)| raw),
        supports_reasoning: true,
        supports_tools: true,
        supports_streaming: true,
        supports_resume: true,
    };

    // 5-7. Shared native CLI runtimes (`kilo acp`, `kimi acp`, `kiro-cli chat`) via `alpha-cli-runtime`.
    let mut providers_out = vec![chatgpt_status, antigravity_status, claude_status, copilot_status];
    let probed_clis = {
        use std::sync::{Mutex, OnceLock};
        static CLI_CACHE: OnceLock<Mutex<Option<(std::time::Instant, Vec<alpha_cli_runtime::CliRuntimeDiscovery>)>>> =
            OnceLock::new();
        let cache = CLI_CACHE.get_or_init(|| Mutex::new(None));
        let cached = cache
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|(ts, _)| ts.elapsed() < Duration::from_secs(15));
        if let Some((_, rows)) = cached {
            rows
        } else {
            let dirs = alpha_cli_runtime::augmented_search_dirs();
            let specs = alpha_cli_runtime::builtin_cli_registry();
            let fresh: Vec<alpha_cli_runtime::CliRuntimeDiscovery> = specs
                .iter()
                .filter(|s| matches!(s.id.as_str(), "kilo" | "kimi" | "kiro"))
                .map(|s| alpha_cli_runtime::discover_runtime_inner(s, &dirs, true))
                .collect();
            if let Ok(mut g) = cache.lock() {
                *g = Some((std::time::Instant::now(), fresh.clone()));
            }
            fresh
        }
    };
    for rt in probed_clis {
        let rt_id = rt.id.clone();
        let is_auth = rt.auth_state == alpha_cli_runtime::CliAuthState::Authenticated;
        let is_active = active_provider_norm
            .as_deref()
            .is_some_and(|p| p.contains(&rt_id));
        let cli_label = match rt.id.as_str() {
            "kilo" => "kilo acp",
            "kimi" => "kimi acp",
            "kiro" => "kiro-cli chat",
            _ => "cli",
        }
        .to_string();
        let proto_s = match rt.protocol {
            alpha_cli_runtime::CliProtocol::Acp => "acp",
            alpha_cli_runtime::CliProtocol::StreamJson => "stream_json",
            alpha_cli_runtime::CliProtocol::OAuthDaemon => "oauth_daemon",
            alpha_cli_runtime::CliProtocol::CliArgs => "cli_args",
        }
        .to_string();
        let auth_state_s = match rt.auth_state {
            alpha_cli_runtime::CliAuthState::Authenticated => "authenticated",
            alpha_cli_runtime::CliAuthState::Unauthenticated => "unauthenticated",
            alpha_cli_runtime::CliAuthState::Unknown => "unknown",
        }
        .to_string();
        providers_out.push(CliProviderIntegrationStatus {
            id: rt_id,
            name: rt.display_name,
            cli_label,
            installed: rt.installed,
            executable_path: rt.executable_path,
            version: rt.version,
            protocol: Some(proto_s),
            authenticated: is_auth,
            auth_state: Some(auth_state_s),
            auth_detail: rt.auth_detail,
            auth_hint: Some(rt.auth_hint),
            connected: daemon_connected && rt.installed && is_auth,
            active_for_session: is_active,
            active_session_id: if is_active { target_sid.clone() } else { None },
            active_model: if is_active {
                active_snap.as_ref().and_then(|s| s.model.clone())
            } else {
                None
            },
            is_processing: is_active && active_snap.as_ref().is_some_and(|s| s.is_processing),
            last_error: if is_active {
                active_snap.as_ref().and_then(|s| s.last_error.clone())
            } else {
                None
            },
            raw_status_line: None,
            supports_reasoning: rt.supports_reasoning,
            supports_tools: rt.supports_tool_execution,
            supports_streaming: rt.supports_streaming,
            supports_resume: rt.supports_session_resume,
        });
    }

    Ok(CliIntegrationsSnapshot {
        alpha_installed: alpha_bin.is_some(),
        alpha_path: alpha_bin.map(|p| p.display().to_string()),
        daemon_connected,
        active_session_id: target_sid,
        active_provider: active_snap.as_ref().and_then(|s| s.provider.clone()),
        active_model: active_snap.as_ref().and_then(|s| s.model.clone()),
        providers: providers_out,
    })
}

#[tauri::command]
pub async fn daemon_cycle_model(
    state: tauri::State<'_, AppState>,
    session_id: String,
    direction: i8,
) -> Result<Value, String> {
    state
        .daemon_session
        .model_change_action(&session_id, json!({ "type": "cycle_model", "direction": direction }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_reasoning_effort(
    state: tauri::State<'_, AppState>,
    session_id: String,
    effort: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "set_reasoning_effort", "effort": effort }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_service_tier(
    state: tauri::State<'_, AppState>,
    session_id: String,
    service_tier: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "set_service_tier", "service_tier": service_tier }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_transport(
    state: tauri::State<'_, AppState>,
    session_id: String,
    transport: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "set_transport", "transport": transport }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_context_cap(
    state: tauri::State<'_, AppState>,
    session_id: String,
    max_context_tokens: Option<usize>,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(
            &session_id,
            json!({ "type": "set_context_cap", "session_id": session_id, "max_context_tokens": max_context_tokens }),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_compaction_mode(
    state: tauri::State<'_, AppState>,
    session_id: String,
    mode: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "set_compaction_mode", "mode": mode }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_account_usage(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .account_usage(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_switch_account(
    state: tauri::State<'_, AppState>,
    session_id: String,
    provider: String,
    label: String,
) -> Result<Value, String> {
    let req_type = match provider.to_ascii_lowercase().as_str() {
        "anthropic" | "claude" => "switch_anthropic_account",
        "openai" | "codex" => "switch_openai_account",
        other => return Err(format!("Account switching is supported for anthropic/openai, not '{other}'.")),
    };
    state
        .daemon_session
        .model_change_action(&session_id, json!({ "type": req_type, "label": label }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_notify_auth_changed(
    state: tauri::State<'_, AppState>,
    provider: Option<String>,
) -> Result<(), String> {
    state
        .daemon_session
        .notify_auth_changed_all(provider.as_deref())
        .await;
    Ok(())
}

// === Tools, Features, Agents, Runtime Commands & Swarm ===

#[tauri::command]
pub async fn daemon_list_tools(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Vec<Value>, String> {
    state
        .daemon_session
        .list_tools(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_configure_tools(
    state: tauri::State<'_, AppState>,
    session_id: String,
    enabled: Option<Vec<String>>,
    disabled: Vec<String>,
    system_prompt_append: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .configure_tools(&session_id, enabled, disabled, system_prompt_append)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_feature(
    state: tauri::State<'_, AppState>,
    session_id: String,
    feature: String,
    enabled: bool,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "set_feature", "feature": feature, "enabled": enabled }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_agent_model(
    state: tauri::State<'_, AppState>,
    session_id: String,
    target: String,
    model: Option<String>,
    global: Option<bool>,
) -> Result<Value, String> {
    state
        .daemon_session
        .simple_action(
            &session_id,
            json!({
                "type": "set_agent_model",
                "target": target,
                "model": model,
                "global": global.unwrap_or(false),
            }),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_set_subagent_model(
    state: tauri::State<'_, AppState>,
    session_id: String,
    model: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "set_subagent_model", "model": model }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_run_subagent(
    state: tauri::State<'_, AppState>,
    session_id: String,
    prompt: String,
    subagent_type: Option<String>,
    model: Option<String>,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(
            &session_id,
            json!({
                "type": "run_subagent",
                "prompt": prompt,
                "subagent_type": subagent_type.unwrap_or_else(|| "general".into()),
                "model": model,
            }),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_runtime_command(
    state: tauri::State<'_, AppState>,
    session_id: String,
    command: String,
    args: Option<Vec<String>>,
) -> Result<Value, String> {
    state
        .daemon_session
        .runtime_command(&session_id, &command, args.unwrap_or_default())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_trigger_memory_extraction(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .ack_action(&session_id, json!({ "type": "trigger_memory_extraction" }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_comm_spawn(
    state: tauri::State<'_, AppState>,
    session_id: String,
    initial_message: Option<String>,
    working_dir: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    label: Option<String>,
) -> Result<Value, String> {
    state
        .daemon
        .send_request(
            &alpha_home(),
            json!({
                "type": "comm_spawn",
                "session_id": session_id,
                "initial_message": initial_message,
                "working_dir": working_dir,
                "model": model,
                "effort": effort,
                "label": label,
            }),
            Duration::from_secs(12),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_comm_assign_role(
    state: tauri::State<'_, AppState>,
    session_id: String,
    target_session: String,
    role: String,
) -> Result<Value, String> {
    state
        .daemon
        .send_request(
            &alpha_home(),
            json!({
                "type": "comm_assign_role",
                "session_id": session_id,
                "target_session": target_session,
                "role": role,
            }),
            Duration::from_secs(5),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_comm_plan_decision(
    state: tauri::State<'_, AppState>,
    session_id: String,
    proposer_session: String,
    approved: bool,
    reason: Option<String>,
) -> Result<Value, String> {
    let payload = if approved {
        json!({
            "type": "comm_approve_plan",
            "session_id": session_id,
            "proposer_session": proposer_session,
        })
    } else {
        json!({
            "type": "comm_reject_plan",
            "session_id": session_id,
            "proposer_session": proposer_session,
            "reason": reason,
        })
    };
    state
        .daemon
        .send_request(&alpha_home(), payload, Duration::from_secs(5))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_comm_list_channels(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon
        .send_request(
            &alpha_home(),
            json!({ "type": "comm_list_channels", "session_id": session_id }),
            Duration::from_secs(5),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn daemon_reload_server(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Value, String> {
    state
        .daemon_session
        .runtime_command(&session_id, "server_reload", Vec::new())
        .await
        .map_err(|e| e.to_string())
}

// === Shared Config, Skills, Slash Commands, Workspace Files & Git ===

#[tauri::command]
pub fn get_alpha_config() -> AlphaConfigSnapshot {
    read_alpha_config(&alpha_home())
}

#[tauri::command]
pub fn save_alpha_config_patch(patches: Vec<ConfigPatchEntry>) -> Result<AlphaConfigSnapshot, String> {
    patch_alpha_config(&alpha_home(), &patches)
}

#[tauri::command]
pub fn export_full_config() -> Result<Value, String> {
    export_config_bundle(&alpha_home())
}

#[tauri::command]
pub fn import_full_config(bundle: Value) -> Result<Vec<String>, String> {
    import_config_bundle(&alpha_home(), &bundle)
}

#[tauri::command]
pub fn list_skills(project_id: Option<String>) -> Vec<DiscoveredSkill> {
    let ws = resolve_project_root(project_id.as_deref());
    discover_skills(&alpha_home(), ws.as_deref())
}

#[tauri::command]
pub fn save_skill(
    project_id: Option<String>,
    scope: String,
    name: String,
    content: String,
) -> Result<DiscoveredSkill, String> {
    let ws = resolve_project_root(project_id.as_deref());
    save_custom_skill(&alpha_home(), ws.as_deref(), &scope, &name, &content)
}

#[tauri::command]
pub fn read_skill_file(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let canon = p.canonicalize().map_err(|e| format!("Skill path invalid: {e}"))?;
    if canon.file_name().and_then(|s| s.to_str()) != Some("SKILL.md") {
        return Err("Only SKILL.md files may be read through this command.".to_string());
    }
    std::fs::read_to_string(&canon).map_err(|e| format!("Could not read skill: {e}"))
}

#[tauri::command]
pub fn list_slash_commands(project_id: Option<String>) -> Vec<SlashCommandDef> {
    let ws = resolve_project_root(project_id.as_deref());
    list_all_slash_commands(&alpha_home(), ws.as_deref())
}

#[tauri::command]
pub async fn run_slash_command(
    state: tauri::State<'_, AppState>,
    session_id: Option<String>,
    project_id: Option<String>,
    raw_input: String,
) -> Result<SlashCommandOutcome, String> {
    let ws = resolve_project_root(project_id.as_deref());
    Ok(execute_slash_command(
        &state.daemon_session,
        &alpha_home(),
        ws.as_deref(),
        session_id.as_deref(),
        &raw_input,
    )
    .await)
}

#[tauri::command]
pub fn write_workspace_file(
    project_id: String,
    relative_path: String,
    content: String,
) -> Result<usize, String> {
    let root = require_project_root(&project_id)?;
    write_workspace_file_safe(&root, &relative_path, &content)
}

#[tauri::command]
pub fn delete_workspace_file(
    project_id: String,
    relative_path: String,
) -> Result<(), String> {
    let root = require_project_root(&project_id)?;
    delete_workspace_file_safe(&root, &relative_path)
}

#[tauri::command]
pub fn create_workspace_dir(
    project_id: String,
    relative_path: String,
) -> Result<(), String> {
    let root = require_project_root(&project_id)?;
    create_workspace_dir_safe(&root, &relative_path)
}

#[tauri::command]
pub fn get_workspace_git_diff(
    project_id: String,
    relative_path: Option<String>,
    staged: Option<bool>,
) -> Result<GitDiffSnapshot, String> {
    let root = require_project_root(&project_id)?;
    get_git_diff_snapshot(&root, relative_path.as_deref(), staged.unwrap_or(false))
}

#[tauri::command]
pub fn git_stage_files(
    project_id: String,
    paths: Vec<String>,
    unstage: Option<bool>,
) -> Result<(), String> {
    let root = require_project_root(&project_id)?;
    git_stage_paths(&root, &paths, unstage.unwrap_or(false))
}

#[tauri::command]
pub fn git_revert_file(
    project_id: String,
    relative_path: String,
) -> Result<String, String> {
    let root = require_project_root(&project_id)?;
    git_revert_file_safe(&root, &relative_path)
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PerChatModelSelection {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub api_method: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub alpha_swarm: bool,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub updated_at: String,
}

fn chat_models_file_path() -> PathBuf {
    alpha_home().join("desktop-chat-models.json")
}

fn load_chat_models_map() -> std::collections::BTreeMap<String, PerChatModelSelection> {
    let path = chat_models_file_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return std::collections::BTreeMap::new();
    };
    serde_json::from_str(crate::mcp_config::strip_utf8_bom(&raw)).unwrap_or_default()
}

/// Return all persisted per-chat model selections keyed by conversation/session ID.
#[tauri::command]
pub fn get_chat_models() -> std::collections::BTreeMap<String, PerChatModelSelection> {
    load_chat_models_map()
}

/// Persist model selection for a SINGLE conversation/session ID.
/// Never touches global settings, TUI config, or any other conversation.
#[tauri::command]
pub fn set_chat_model(
    chat_id: String,
    selection: PerChatModelSelection,
) -> Result<PerChatModelSelection, String> {
    let key = chat_id.trim();
    if key.is_empty() {
        return Err("Chat ID cannot be empty.".to_string());
    }
    let mut map = load_chat_models_map();
    let mut entry = selection;
    if entry.updated_at.trim().is_empty() {
        entry.updated_at = chrono::Utc::now().to_rfc3339();
    }
    map.insert(key.to_string(), entry.clone());
    crate::mcp_config::write_json_atomic(&chat_models_file_path(), &map)?;
    Ok(entry)
}

#[tauri::command]
pub fn remove_chat_model(chat_id: String) -> Result<(), String> {
    let key = chat_id.trim();
    if key.is_empty() {
        return Ok(());
    }
    let mut map = load_chat_models_map();
    if map.remove(key).is_some() {
        crate::mcp_config::write_json_atomic(&chat_models_file_path(), &map)?;
    }
    Ok(())
}

#[tauri::command]
pub fn git_commit_changes(
    project_id: String,
    message: String,
) -> Result<String, String> {
    let root = require_project_root(&project_id)?;
    git_commit_safe(&root, &message)
}

#[tauri::command]
pub fn git_list_project_branches(project_id: String) -> Result<GitBranchList, String> {
    let root = require_project_root(&project_id)?;
    git_list_branches(&root)
}

#[tauri::command]
pub fn git_checkout_project_branch(
    project_id: String,
    branch: String,
    create: Option<bool>,
) -> Result<String, String> {
    let root = require_project_root(&project_id)?;
    git_checkout_branch_safe(&root, &branch, create.unwrap_or(false))
}

#[tauri::command]
pub fn git_list_project_worktrees(project_id: String) -> Result<Vec<GitWorktreeEntry>, String> {
    let root = require_project_root(&project_id)?;
    git_list_worktrees(&root)
}

#[tauri::command]
pub fn search_workspace_files(
    project_id: String,
    query: String,
    max_results: Option<usize>,
) -> Result<Vec<WorkspaceSearchHit>, String> {
    let root = require_project_root(&project_id)?;
    search_workspace_files_safe(&root, &query, max_results.unwrap_or(80))
}

#[tauri::command]
pub fn launch_provider_login(provider: String) -> Result<String, String> {
    let clean: String = provider
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    if clean.is_empty() {
        return Err("Provider name cannot be empty.".to_string());
    }
    let command_text = if clean.eq_ignore_ascii_case("antigravity") {
        if let Some(agy_bin) = find_agy_binary() {
            format!(
                "& '{}' acp --login",
                agy_bin.display().to_string().replace('\'', "''")
            )
        } else {
            "agy acp --login".to_string()
        }
    } else if matches!(clean.to_ascii_lowercase().as_str(), "kilo" | "kimi" | "kiro") {
        let lower = clean.to_ascii_lowercase();
        let dirs = alpha_cli_runtime::augmented_search_dirs();
        let specs = alpha_cli_runtime::builtin_cli_registry();
        let exe_opt = specs
            .iter()
            .find(|s| s.id == lower)
            .and_then(|s| alpha_cli_runtime::discover_runtime(s, &dirs).executable_path);
        let login_args = match lower.as_str() {
            "kilo" => "auth login",
            "kimi" => "login",
            "kiro" => "login",
            _ => "login",
        };
        if let Some(bin) = exe_opt {
            format!("& '{}' {login_args}", bin.replace('\'', "''"))
        } else {
            let fallback = if lower == "kiro" { "kiro-cli" } else { lower.as_str() };
            format!("{fallback} {login_args}")
        }
    } else if let Some(alpha_bin) = find_alpha_binary() {
        format!(
            "& '{}' login --provider {}",
            alpha_bin.display().to_string().replace('\'', "''"),
            clean
        )
    } else {
        return Err("Neither `agy` nor compiled `alpha` binary was found on PATH.".to_string());
    };

    #[cfg(windows)]
    {
        Command::new("powershell.exe")
            .args(["-NoExit", "-Command", &command_text])
            .spawn()
            .map_err(|e| format!("Could not launch login terminal: {e}"))?;
        Ok(format!("Launched official login flow for `{clean}` in a terminal window."))
    }
    #[cfg(not(windows))]
    {
        Err(format!("Run `{command_text}` in your terminal to complete sign-in."))
    }
}

#[cfg(test)]
mod cli_integration_tests {
    use super::*;

    #[test]
    fn parses_alpha_auth_status_lines_for_chatgpt_and_antigravity() {
        let sample = "\
Provider Status:
  openai       | available   | OAuth (account: openai-1) | source: ~/.alpha/openai-auth.json | runtime + tool validated
  antigravity  | available   | OAuth | source: Official Antigravity CLI: C:\\Users\\gokul\\AppData\\Local\\agy\\bin\\agy.EXE
  anthropic    | unavailable | Not logged in
";
        let (o_avail, o_detail, _) =
            parse_alpha_auth_status_line(sample, "openai").expect("openai row");
        assert!(o_avail);
        assert!(o_detail.contains("openai-auth.json"));

        let (a_avail, a_detail, _) =
            parse_alpha_auth_status_line(sample, "antigravity").expect("antigravity row");
        assert!(a_avail);
        assert!(a_detail.contains("agy.EXE"));

        let tsv_sample = "\
openai\tavailable\tOAuth\tOAuth (account: `openai-1`)\treadiness: request valid · source: ~/.alpha/openai-auth.json\truntime validated
antigravity\tavailable\tOAuth\tOAuth\treadiness: authenticated · source: Official Antigravity CLI: C:\\Users\\gokul\\AppData\\Local\\agy\\bin\\agy.EXE\tnot validated
";
        let (t_o_avail, t_o_detail, _) =
            parse_alpha_auth_status_line(tsv_sample, "openai").expect("tsv openai row");
        assert!(t_o_avail);
        assert!(t_o_detail.contains("openai-auth.json"));
        let (t_a_avail, t_a_detail, _) =
            parse_alpha_auth_status_line(tsv_sample, "antigravity").expect("tsv agy row");
        assert!(t_a_avail);
        assert!(t_a_detail.contains("agy.EXE"));
    }

    #[test]
    fn runtime_key_json_maps_chatgpt_antigravity_claude_and_copilot_routes() {
        assert_eq!(
            runtime_key_json("openai-oauth@openai-1", "OpenAI"),
            json!({ "kind": "open-a-i-o-auth" })
        );
        assert_eq!(
            runtime_key_json("antigravity", "Antigravity"),
            json!({ "kind": "antigravity" })
        );
        assert_eq!(
            runtime_key_json("acp", "Antigravity"),
            json!({ "kind": "antigravity" })
        );
        assert_eq!(
            runtime_key_json("https", "Antigravity"),
            json!({ "kind": "antigravity" })
        );
        assert_eq!(
            runtime_key_json("claude-oauth", "Claude"),
            json!({ "kind": "claude-o-auth" })
        );
        assert_eq!(
            runtime_key_json("copilot", "GitHub Copilot"),
            json!({ "kind": "copilot" })
        );
        assert_eq!(
            runtime_key_json("openai-api", "OpenAI"),
            json!({ "kind": "open-a-i-api-key" })
        );
    }

    #[tokio::test]
    async fn live_alpha_serve_switches_between_chatgpt_and_antigravity_routes() {
        let Some(alpha_bin) = find_alpha_binary() else {
            return;
        };
        let home = alpha_home();
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let mut spawned_child: Option<std::process::Child> = None;
        if !crate::daemon_client::discover_daemon_endpoints(&home, &sys)
            .iter()
            .any(|e| e.alive)
        {
            let mut cmd = Command::new(&alpha_bin);
            cmd.arg("serve")
                .env("PATH", augmented_windows_path())
                .stdout(Stdio::null())
                .stderr(daemon_stderr_stdio(&home));
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            spawned_child = Some(cmd.spawn().expect("spawn alpha serve"));
            for _ in 0..24 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
                if crate::daemon_client::discover_daemon_endpoints(&home, &sys)
                    .iter()
                    .any(|e| e.alive)
                {
                    break;
                }
            }
        }

        let mgr = crate::daemon_session::DaemonSessionManager::default();
        let attached = mgr
            .attach_session(&home, Some(r"D:\alpha-code-main".to_string()), None, true)
            .await
            .expect("attach to live alpha serve");
        let sid = attached.session_id.clone();
        let cat = mgr
            .get_model_catalog(&sid, true)
            .await
            .expect("fetch live model catalog");
        let routes = cat
            .get("available_model_routes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        println!("LIVE CATALOG ROUTE COUNT: {}", routes.len());
        for r in routes.iter().take(20) {
            println!(
                "  route: model={} provider={} api_method={} available={}",
                r["model"], r["provider"], r["api_method"], r["available"]
            );
        }

        let find_route = |kind: &str| {
            routes.iter().find(|r| {
                let avail = r.get("available").and_then(Value::as_bool).unwrap_or(true);
                let prov = r.get("provider").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
                let method = r.get("api_method").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
                avail
                    && match kind {
                        "antigravity" => {
                            prov.contains("antigravity") || method.contains("antigravity") || method == "https" || prov == "agy"
                        }
                        "openai" => {
                            method.contains("openai") || prov == "openai" || prov.contains("chatgpt") || prov.contains("codex")
                        }
                        _ => false,
                    }
            })
        };

        if let Some(agy) = find_route("antigravity") {
            let model = agy["model"].as_str().unwrap_or("").to_string();
            let prov = agy["provider"].as_str().unwrap_or("Antigravity").to_string();
            let method = agy["api_method"].as_str().unwrap_or("antigravity").to_string();
            let detail = agy.get("detail").and_then(Value::as_str).unwrap_or("").to_string();
            let resp = mgr
                .model_change_action(
                    &sid,
                    json!({
                        "type": "set_route",
                        "selection": {
                            "model": model,
                            "runtime_key": runtime_key_json(&method, &prov),
                            "api_method": method,
                            "provider_label": prov,
                            "detail": detail,
                        },
                        "automatic_failover": false,
                    }),
                )
                .await
                .expect("switch to Antigravity route must succeed");
            println!("SWITCHED TO ANTIGRAVITY: {}", resp);
            assert!(resp.get("error").is_none() || resp["error"].is_null());
        } else {
            panic!("No available Antigravity route found in live catalog!");
        }

        if let Some(oai) = find_route("openai") {
            let model = oai["model"].as_str().unwrap_or("").to_string();
            let prov = oai["provider"].as_str().unwrap_or("OpenAI").to_string();
            let method = oai["api_method"].as_str().unwrap_or("openai-oauth").to_string();
            let detail = oai.get("detail").and_then(Value::as_str).unwrap_or("").to_string();
            let resp = mgr
                .model_change_action(
                    &sid,
                    json!({
                        "type": "set_route",
                        "selection": {
                            "model": model,
                            "runtime_key": runtime_key_json(&method, &prov),
                            "api_method": method,
                            "provider_label": prov,
                            "detail": detail,
                        },
                        "automatic_failover": false,
                    }),
                )
                .await
                .expect("switch to ChatGPT/OpenAI route must succeed");
            println!("SWITCHED TO CHATGPT: {}", resp);
            assert!(resp.get("error").is_none() || resp["error"].is_null());
        } else {
            panic!("No available OpenAI/ChatGPT route found in live catalog!");
        }

        let _ = mgr.detach_session(&sid).await;
        if let Some(mut child) = spawned_child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    #[test]
    fn finds_chatgpt_oauth_file_in_isolated_alpha_home() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-cli-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let auth_file = dir.join("openai-auth.json");
        std::fs::write(&auth_file, r#"{"access_token":"redacted-test"}"#).unwrap();
        let found = find_chatgpt_oauth_file(&dir);
        assert_eq!(found.as_deref(), Some(auth_file.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn augmented_windows_path_is_non_empty() {
        let p = augmented_windows_path();
        assert!(!p.is_empty());
    }
}
