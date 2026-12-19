use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaemonServerInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub pid: u32,
    pub started_at: String,
    pub session_count: usize,
    pub alive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuntimeOverview {
    pub connection: String,
    pub alpha_home_exists: bool,
    pub alpha_home_path: String,
    pub alpha_binary_path: Option<String>,
    pub daemon_alive: bool,
    pub active_daemon_count: usize,
    pub active_servers: Vec<DaemonServerInfo>,
    pub configured_providers_count: usize,
    pub active_agent_count: usize,
    pub streaming_session_count: usize,
    pub platform_os: String,
    pub platform_arch: String,
    pub total_memory_gb: Option<f64>,
    pub available_memory_gb: Option<f64>,
    pub vision_reachable: bool,
    pub vision_bind: String,
    pub onboarding_needed: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectRecord {
    pub id: String,
    pub name: String,
    pub path: String,
    pub repository: Option<String>,
    pub branch: Option<String>,
    pub last_activity: String,
    pub status: String,
    pub tasks_completed: u32,
    pub tasks_total: u32,
    pub tech_stack: Vec<String>,
    pub pinned: bool,
    pub archived: bool,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreateProjectInput {
    pub name: String,
    pub path: String,
    pub description: Option<String>,
    pub initialize_git: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitChangedFile {
    pub path: String,
    pub status: String,
    pub staged: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitCommitSummary {
    pub hash: String,
    pub summary: String,
    pub relative_date: String,
    pub author: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceSnapshot {
    pub project: ProjectRecord,
    pub exists: bool,
    pub is_git_repo: bool,
    pub branch: Option<String>,
    pub git_files: Vec<GitChangedFile>,
    pub recent_commits: Vec<GitCommitSummary>,
    pub top_entries: Vec<FileEntry>,
    pub readme_preview: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileReadResult {
    pub path: String,
    pub content: String,
    pub truncated: bool,
    pub redacted: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TestRunResult {
    pub command: String,
    pub exit_code: i32,
    pub passed: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PromptSubmission {
    pub prompt: String,
    pub project_id: Option<String>,
    pub model: Option<String>,
    pub mode: String,
    #[serde(default)]
    pub attachments: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PromptSubmitResult {
    pub accepted: bool,
    pub mode: String,
    pub message: String,
    pub task_id: Option<String>,
    pub exit_code: Option<i32>,
    pub output_preview: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentRecord {
    pub id: String,
    pub swarm_id: String,
    pub label: String,
    pub role: String,
    pub assigned_task: Option<String>,
    pub status: String,
    pub progress_pct: Option<u8>,
    pub provider: Option<String>,
    pub context_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub heartbeat_age_secs: Option<u64>,
    pub blocked_by: Vec<String>,
    pub output_tail: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlanTaskNode {
    pub id: String,
    pub swarm_id: String,
    pub content: String,
    pub status: String,
    pub priority: String,
    pub assigned_to: Option<String>,
    pub blocked_by: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SharedContextEntry {
    pub key: String,
    pub value: String,
    pub from_session: String,
    pub from_name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DaemonPlanStatus {
    pub swarm_id: Option<String>,
    pub version: u64,
    pub item_count: usize,
    pub ready_ids: Vec<String>,
    pub blocked_ids: Vec<String>,
    pub active_ids: Vec<String>,
    pub completed_ids: Vec<String>,
    pub failed_ids: Vec<String>,
    pub failed_reasons: std::collections::BTreeMap<String, String>,
    pub cycle_ids: Vec<String>,
    pub unresolved_dependency_ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentToolCallSummary {
    pub name: String,
    pub summary: String,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentDetailSnapshot {
    pub session_id: String,
    pub live: bool,
    pub status: Option<String>,
    pub detail: Option<String>,
    pub role: Option<String>,
    pub swarm_id: Option<String>,
    pub provider_name: Option<String>,
    pub provider_model: Option<String>,
    pub status_age_secs: Option<u64>,
    pub last_activity_age_secs: Option<u64>,
    pub stalled_secs: Option<u64>,
    pub files_touched: Vec<String>,
    pub recent_tool_calls: Vec<AgentToolCallSummary>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentsSnapshot {
    pub connection: String,
    pub live_daemon: bool,
    pub coordinator_session_id: Option<String>,
    pub daemon_error: Option<String>,
    pub agents: Vec<AgentRecord>,
    pub tasks: Vec<PlanTaskNode>,
    pub swarms_loaded: usize,
    pub raw_events_count: usize,
    pub traffic: Vec<crate::swarm_traffic::SwarmTrafficEntry>,
    pub shared_context: Vec<SharedContextEntry>,
    pub plan_status: Option<DaemonPlanStatus>,
}

#[derive(Clone, Debug, Serialize)]
pub struct VisionApprovalPrompt {
    pub ticket_id: u64,
    pub action_summary: String,
    pub reason: String,
    pub risk_level: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct VisionWindowInfo {
    pub id: String,
    pub title: String,
    pub app: String,
    pub width: i32,
    pub height: i32,
    pub focused: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct VisionAuditEntry {
    pub timestamp_ms: u64,
    pub actor: String,
    pub event: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct VisionStatus {
    pub reachable: bool,
    pub sidecar_managed: bool,
    pub bind_addr: String,
    pub state: String,
    pub os: String,
    pub display_server: String,
    pub screen_capture_supported: bool,
    pub mouse_control_supported: bool,
    pub keyboard_control_supported: bool,
    pub unsupported_reasons: Vec<String>,
    pub provider: String,
    pub model: String,
    pub local_only: bool,
    pub mic_streaming: bool,
    pub voice_mode: String,
    pub hud_exclusion_active: bool,
    pub active_agent: Option<String>,
    pub active_action: Option<String>,
    pub active_window: Option<String>,
    pub connected_display: Option<String>,
    pub preview_data_url: Option<String>,
    pub pending_approval: Option<VisionApprovalPrompt>,
    pub windows: Vec<VisionWindowInfo>,
    pub audit_log: Vec<VisionAuditEntry>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActivityEvent {
    pub id: String,
    pub timestamp: String,
    pub event_type: String,
    pub title: String,
    pub detail: String,
    pub project_name: Option<String>,
    pub agent_label: Option<String>,
    pub severity: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttachmentMetadata {
    pub path: String,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub description: String,
    pub env_var: String,
    pub configured: bool,
    pub local: bool,
    pub default_model: String,
    pub selected_model: Option<String>,
    pub manual_models: Vec<String>,
    pub shadowed_builtin: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct McpServerSummary {
    pub name: String,
    pub transport: String,
    pub target_label: String,
    pub has_auth_header: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredDesktopSettings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_provider")]
    pub default_provider: String,
    #[serde(default)]
    pub default_model: String,
    #[serde(default)]
    pub provider_selected_models: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub manual_models: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub active_conversation_id: Option<String>,
    #[serde(default)]
    pub telemetry_enabled: bool,
    #[serde(default = "default_max_agents")]
    pub swarm_max_concurrent_agents: u32,
    #[serde(default = "default_depth")]
    pub swarm_max_delegation_depth: u32,
    #[serde(default = "default_token_budget")]
    pub swarm_default_token_budget: u64,
    #[serde(default = "default_true")]
    pub vision_local_only: bool,
    #[serde(default = "default_vision_bind")]
    pub vision_bind_addr: String,
    #[serde(default = "default_true")]
    pub vision_require_approval: bool,
    #[serde(default)]
    pub vision_mic_allowed: bool,
    #[serde(default = "default_true")]
    pub auto_open_last_project: bool,
    #[serde(default)]
    pub reduce_motion_override: bool,
    #[serde(default)]
    pub advanced_mode: bool,
}

fn default_theme() -> String {
    "dark".to_string()
}
fn default_provider() -> String {
    "ollama".to_string()
}
fn default_max_agents() -> u32 {
    8
}
fn default_depth() -> u32 {
    2
}
fn default_token_budget() -> u64 {
    200_000
}
fn default_true() -> bool {
    true
}
fn default_vision_bind() -> String {
    "127.0.0.1:8791".to_string()
}

impl Default for StoredDesktopSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            default_provider: default_provider(),
            default_model: String::new(),
            provider_selected_models: std::collections::BTreeMap::new(),
            manual_models: std::collections::BTreeMap::new(),
            active_conversation_id: None,
            telemetry_enabled: false,
            swarm_max_concurrent_agents: default_max_agents(),
            swarm_max_delegation_depth: default_depth(),
            swarm_default_token_budget: default_token_budget(),
            vision_local_only: true,
            vision_bind_addr: default_vision_bind(),
            vision_require_approval: true,
            vision_mic_allowed: false,
            auto_open_last_project: true,
            reduce_motion_override: false,
            advanced_mode: false,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct AppSettings {
    pub theme: String,
    pub default_provider: String,
    pub default_model: String,
    pub provider_selected_models: std::collections::BTreeMap<String, String>,
    pub manual_models: std::collections::BTreeMap<String, Vec<String>>,
    pub active_conversation_id: Option<String>,
    pub telemetry_enabled: bool,
    pub swarm_max_concurrent_agents: u32,
    pub swarm_max_delegation_depth: u32,
    pub swarm_default_token_budget: u64,
    pub vision_local_only: bool,
    pub vision_bind_addr: String,
    pub vision_require_approval: bool,
    pub vision_mic_allowed: bool,
    pub auto_open_last_project: bool,
    pub reduce_motion_override: bool,
    pub advanced_mode: bool,
    pub providers: Vec<ProviderStatus>,
    pub mcp_servers: Vec<McpServerSummary>,
    pub config_path: String,
    pub mcp_config_path: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SaveSettingsInput {
    pub theme: Option<String>,
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub telemetry_enabled: Option<bool>,
    pub swarm_max_concurrent_agents: Option<u32>,
    pub swarm_max_delegation_depth: Option<u32>,
    pub swarm_default_token_budget: Option<u64>,
    pub vision_local_only: Option<bool>,
    pub vision_bind_addr: Option<String>,
    pub vision_require_approval: Option<bool>,
    pub vision_mic_allowed: Option<bool>,
    pub auto_open_last_project: Option<bool>,
    pub reduce_motion_override: Option<bool>,
    pub advanced_mode: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActionReply {
    pub ok: bool,
    pub message: String,
}
