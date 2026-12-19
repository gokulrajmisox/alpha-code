export type ThemeMode = "dark" | "light" | "system";

export type AppRoute =
  | "home"
  | "projects"
  | "workspace"
  | "agents"
  | "vision"
  | "activity"
  | "settings";

export type ExecutionMode = "assist" | "autonomous" | "review";

export type ConnectionState = "connected" | "degraded" | "offline" | "loading";

export interface RuntimeOverview {
  connection: ConnectionState;
  alpha_home_exists: boolean;
  alpha_home_path: string;
  alpha_binary_path: string | null;
  daemon_alive: boolean;
  active_daemon_count: number;
  active_servers: DaemonServerInfo[];
  configured_providers_count: number;
  active_agent_count: number;
  streaming_session_count: number;
  platform_os: string;
  platform_arch: string;
  total_memory_gb: number | null;
  available_memory_gb: number | null;
  vision_reachable: boolean;
  vision_bind: string;
  onboarding_needed: boolean;
  notes: string[];
}

export interface DaemonServerInfo {
  id: string;
  name: string;
  version: string;
  pid: number;
  started_at: string;
  session_count: number;
  alive: boolean;
}

export type ProjectStatus = "idle" | "working" | "review" | "error" | "archived";

export interface ProjectRecord {
  id: string;
  name: string;
  path: string;
  repository: string | null;
  branch: string | null;
  last_activity: string;
  status: ProjectStatus;
  tasks_completed: number;
  tasks_total: number;
  tech_stack: string[];
  pinned: boolean;
  archived: boolean;
  description: string | null;
}

export interface CreateProjectInput {
  name: string;
  path: string;
  description?: string;
  initialize_git?: boolean;
}

export interface WorkspaceSnapshot {
  project: ProjectRecord;
  exists: boolean;
  is_git_repo: boolean;
  branch: string | null;
  git_files: GitChangedFile[];
  recent_commits: GitCommitSummary[];
  top_entries: FileEntry[];
  readme_preview: string | null;
}

export interface GitChangedFile {
  path: string;
  status: string;
  staged: boolean;
}

export interface GitCommitSummary {
  hash: string;
  summary: string;
  relative_date: string;
  author: string;
}

export interface FileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size_bytes: number;
}

export interface FileReadResult {
  path: string;
  content: string;
  truncated: boolean;
  redacted: boolean;
}

export interface TestRunResult {
  command: string;
  exit_code: number;
  passed: boolean;
  duration_ms: number;
  stdout: string;
  stderr: string;
}

export type AgentStatus =
  | "idle"
  | "working"
  | "paused"
  | "waiting_approval"
  | "completed"
  | "failed"
  | "stopped";

export interface AgentRecord {
  id: string;
  swarm_id: string;
  label: string;
  role: string;
  assigned_task: string | null;
  status: AgentStatus;
  progress_pct: number | null;
  provider: string | null;
  context_tokens: number | null;
  output_tokens: number | null;
  heartbeat_age_secs: number | null;
  blocked_by: string[];
  output_tail: string | null;
}

export interface PlanTaskNode {
  id: string;
  swarm_id: string;
  content: string;
  status: string;
  priority: string;
  assigned_to: string | null;
  blocked_by: string[];
}

export interface AgentsSnapshot {
  connection: ConnectionState;
  agents: AgentRecord[];
  tasks: PlanTaskNode[];
  swarms_loaded: number;
  raw_events_count: number;
}

export interface PromptSubmission {
  prompt: string;
  project_id: string | null;
  model: string | null;
  mode: ExecutionMode;
  attachments: string[];
}

export interface PromptSubmitResult {
  accepted: boolean;
  mode: string;
  message: string;
  task_id: string | null;
  exit_code: number | null;
  output_preview: string | null;
}

export interface VisionApprovalPrompt {
  ticket_id: number;
  action_summary: string;
  reason: string;
  risk_level: string;
}

export interface VisionWindowInfo {
  id: string;
  title: string;
  app: string;
  width: number;
  height: number;
  focused: boolean;
}

export interface VisionAuditEntry {
  timestamp_ms: number;
  actor: string;
  event: string;
  detail: string;
}

export interface VisionStatus {
  reachable: boolean;
  sidecar_managed: boolean;
  bind_addr: string;
  state: string;
  os: string;
  display_server: string;
  screen_capture_supported: boolean;
  mouse_control_supported: boolean;
  keyboard_control_supported: boolean;
  unsupported_reasons: string[];
  provider: string;
  model: string;
  local_only: boolean;
  mic_streaming: boolean;
  voice_mode: string;
  hud_exclusion_active: boolean;
  active_agent: string | null;
  active_action: string | null;
  active_window: string | null;
  connected_display: string | null;
  preview_data_url: string | null;
  pending_approval: VisionApprovalPrompt | null;
  windows: VisionWindowInfo[];
  audit_log: VisionAuditEntry[];
  error: string | null;
}

export type ActivityEventType =
  | "agent_started"
  | "task_assigned"
  | "file_modified"
  | "test_executed"
  | "visual_verification"
  | "task_completed"
  | "error"
  | "recovery"
  | "system";

export interface ActivityEvent {
  id: string;
  timestamp: string;
  event_type: ActivityEventType;
  title: string;
  detail: string;
  project_name: string | null;
  agent_label: string | null;
  severity: "info" | "success" | "warning" | "error";
}

export interface AttachmentMetadata {
  path: string;
  name: string;
  size: number;
}

export interface ProviderStatus {
  id: string;
  name: string;
  description: string;
  env_var: string;
  configured: boolean;
  local: boolean;
  default_model: string;
}

export interface McpServerSummary {
  name: string;
  transport: string;
  target_label: string;
  has_auth_header: boolean;
  enabled: boolean;
}

export interface AppSettings {
  theme: ThemeMode;
  default_provider: string;
  default_model: string;
  telemetry_enabled: boolean;
  swarm_max_concurrent_agents: number;
  swarm_max_delegation_depth: number;
  swarm_default_token_budget: number;
  vision_local_only: boolean;
  vision_bind_addr: string;
  vision_require_approval: boolean;
  vision_mic_allowed: boolean;
  auto_open_last_project: boolean;
  reduce_motion_override: boolean;
  advanced_mode: boolean;
  providers: ProviderStatus[];
  mcp_servers: McpServerSummary[];
  config_path: string;
  mcp_config_path: string;
}

export interface SaveSettingsInput {
  theme?: ThemeMode;
  default_provider?: string;
  default_model?: string;
  telemetry_enabled?: boolean;
  swarm_max_concurrent_agents?: number;
  swarm_max_delegation_depth?: number;
  swarm_default_token_budget?: number;
  vision_local_only?: boolean;
  vision_bind_addr?: string;
  vision_require_approval?: boolean;
  vision_mic_allowed?: boolean;
  auto_open_last_project?: boolean;
  reduce_motion_override?: boolean;
  advanced_mode?: boolean;
}

export interface ToastMessage {
  id: string;
  title: string;
  description?: string;
  tone: "info" | "success" | "warning" | "error";
  undoLabel?: string;
  onUndo?: () => void;
}
