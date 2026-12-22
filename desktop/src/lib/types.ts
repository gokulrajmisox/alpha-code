export type ThemeMode = "dark" | "light" | "system";

export type AppRoute =
  | "home"
  | "projects"
  | "workspace"
  | "agents"
  | "vision"
  | "memory"
  | "product"
  | "activity"
  | "weather"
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

export type AgentControlAction =
  | "start"
  | "wake"
  | "resume"
  | "retry"
  | "reassign"
  | "replace"
  | "salvage"
  | "stop"
  | "cancel"
  | "pause";

export interface SwarmTrafficEntry {
  id: string;
  timestamp_ms: number;
  from: string;
  to: string;
  report: boolean;
  estimated_tokens: number | null;
  source: string;
  status: string;
  task_id: string | null;
  summary: string | null;
}

export interface DesktopCommLogRecord {
  id: string;
  timestamp_ms: number;
  from: string;
  to: string;
  kind: string;
  delivery: string | null;
  task_id: string | null;
  summary: string | null;
  status: string;
  error: string | null;
}

export interface SwarmTrafficFeed {
  daemon_traffic: SwarmTrafficEntry[];
  desktop_comm_log: DesktopCommLogRecord[];
  combined_edges: SwarmTrafficEntry[];
}

export interface SharedContextEntry {
  key: string;
  value: string;
  from_session: string;
  from_name: string | null;
}

export interface DaemonPlanStatus {
  swarm_id: string | null;
  version: number;
  item_count: number;
  ready_ids: string[];
  blocked_ids: string[];
  active_ids: string[];
  completed_ids: string[];
  failed_ids: string[];
  failed_reasons: Record<string, string>;
  cycle_ids: string[];
  unresolved_dependency_ids: string[];
}

export interface AgentToolCallSummary {
  name: string;
  summary: string;
  status: string | null;
}

export interface AgentDetailSnapshot {
  session_id: string;
  live: boolean;
  status: string | null;
  detail: string | null;
  role: string | null;
  swarm_id: string | null;
  provider_name: string | null;
  provider_model: string | null;
  status_age_secs: number | null;
  last_activity_age_secs: number | null;
  stalled_secs: number | null;
  files_touched: string[];
  recent_tool_calls: AgentToolCallSummary[];
  error: string | null;
}

export interface DaemonConnectionStatus {
  connected: boolean;
  daemon_alive: boolean;
  server_name: string | null;
  server_id: string | null;
  server_version: string | null;
  pid: number | null;
  endpoint: string | null;
  socket_path: string | null;
  swarm_count: number;
  coordinator_session_id: string | null;
  supported_task_actions: string[];
  unsupported_actions: string[];
  last_error: string | null;
  reconnect_attempts: number;
}

export interface AgentsSnapshot {
  connection: ConnectionState;
  live_daemon: boolean;
  coordinator_session_id: string | null;
  daemon_error: string | null;
  agents: AgentRecord[];
  tasks: PlanTaskNode[];
  swarms_loaded: number;
  raw_events_count: number;
  traffic: SwarmTrafficEntry[];
  shared_context: SharedContextEntry[];
  plan_status: DaemonPlanStatus | null;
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

// =====================================================================
// DETERMINISTIC AGENT HARNESS EXECUTION TYPES
// =====================================================================

export type ExecutionStatus =
  | "CREATED"
  | "QUEUED"
  | "INITIALIZING"
  | "RUNNING"
  | "THINKING"
  | "TOOL_CALLING"
  | "WAITING_FOR_TOOL"
  | "FINALIZING"
  | "COMPLETED"
  | "FAILED"
  | "CANCELLED"
  | "TIMED_OUT"
  | "BUDGET_EXCEEDED";

export function isTerminalExecutionStatus(status: ExecutionStatus): boolean {
  return (
    status === "COMPLETED" ||
    status === "FAILED" ||
    status === "CANCELLED" ||
    status === "TIMED_OUT" ||
    status === "BUDGET_EXCEEDED"
  );
}

export interface ExecutionBudget {
  max_iterations: number;
  max_tool_calls: number;
  max_parallel_agents: number;
  tool_timeout_secs: number;
  model_timeout_secs: number;
  total_timeout_secs: number;
  max_retries: number;
  max_consecutive_identical_tool_calls: number;
  max_no_progress_rounds: number;
  max_delegation_depth: number;
}

export interface ExecutionMetrics {
  iterations: number;
  tool_calls: number;
  retries: number;
  input_tokens: number;
  output_tokens: number;
  elapsed_ms: number;
  agents_spawned: number;
  identical_tool_streak: number;
}

export interface ExecutionRecord {
  id: string;
  session_id: string;
  parent_execution_id: string | null;
  project_id: string | null;
  agent_id: string | null;
  agent_role: string | null;
  provider_id: string | null;
  model_id: string | null;
  mode: string;
  prompt: string;
  status: ExecutionStatus;
  stage_label: string;
  created_at: string;
  started_at: string | null;
  completed_at: string | null;
  updated_at: string;
  output_text: string;
  error_message: string | null;
  stop_reason: string | null;
  budget: ExecutionBudget;
  metrics: ExecutionMetrics;
  warnings: string[];
  deduplicated: boolean;
}

export interface ExecutionEvent {
  execution_id: string;
  session_id: string;
  agent_id: string | null;
  event_type: string;
  sequence_number: number;
  timestamp: string;
  status: ExecutionStatus;
  payload: Record<string, unknown>;
}

export interface ExecutionAgentRecord {
  id: string;
  execution_id: string;
  parent_agent_id: string | null;
  role: string;
  provider_id: string;
  model_id: string;
  status: ExecutionStatus;
  started_at: string | null;
  completed_at: string | null;
  output_text: string;
  error_message: string | null;
  metrics: ExecutionMetrics;
}

export interface ExecutionDetail {
  execution: ExecutionRecord;
  events: ExecutionEvent[];
  agents: ExecutionAgentRecord[];
}

export interface ExecutionSessionSummary {
  session_id: string;
  last_prompt: string;
  last_status: string;
  last_updated_at: string;
  execution_count: number;
  active_count: number;
}

export interface StartExecutionInput {
  session_id?: string | null;
  prompt: string;
  project_id?: string | null;
  provider_id?: string | null;
  model?: string | null;
  mode?: string | null;
  agent_profile_id?: string | null;
  multi_agent?: boolean;
  attachments?: string[];
  budget_override?: Partial<ExecutionBudget> | null;
  client_request_id?: string | null;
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

export interface ProviderCapabilities {
  streaming: boolean;
  tool_calling: boolean;
  vision: boolean;
  structured_output: boolean;
  context_window: number;
  output_limit: number;
}

export interface ProviderRegistryEntry {
  id: string;
  name: string;
  description: string;
  protocol: string;
  base_url: string;
  env_var: string;
  configured: boolean;
  local: boolean;
  custom: boolean;
  default_model: string;
  selected_model?: string | null;
  manual_models?: string[];
  shadowed_builtin?: boolean;
  fallback_env_var?: string | null;
  capabilities: ProviderCapabilities;
}

export interface ProviderDiagnosticReport {
  provider_id: string;
  provider_name: string;
  protocol: string;
  config_valid: boolean;
  base_url_valid: boolean;
  endpoint_url: string;
  auth_configured: boolean;
  discovery_status: string;
  discovered_count: number;
  selected_model: string;
  selected_model_in_catalog: boolean | null;
  http_status: number | null;
  error_category: string | null;
  request_id: string | null;
  message: string;
  suggested_action: string | null;
  shadowed_builtin: boolean;
}

export interface ProviderGenerationTestResult {
  provider_id: string;
  model_id: string;
  ok: boolean;
  duration_ms: number;
  output_preview: string | null;
  error: string | null;
  endpoint_url: string;
}

export interface ConversationRecord {
  id: string;
  title: string;
  project_id: string | null;
  provider_id: string | null;
  model_id: string | null;
  archived: boolean;
  message_count: number;
  created_at: string;
  updated_at: string;
  last_message_at: string | null;
  metadata_json: string;
}

export interface ConversationMessageRecord {
  id: string;
  conversation_id: string;
  execution_id: string | null;
  role: "user" | "assistant" | "system" | "tool" | string;
  content: string;
  provider_id: string | null;
  model_id: string | null;
  status: string;
  error_message: string | null;
  seq: number;
  created_at: string;
  updated_at: string;
  metadata_json: string;
}

export interface CustomProviderConfig {
  id: string;
  name: string;
  base_url: string;
  protocol: string;
  env_var: string;
  default_model: string;
  streaming: boolean;
  tool_calling: boolean;
  vision: boolean;
  structured_output: boolean;
  context_window: number;
  output_limit: number;
  local: boolean;
}

export interface ProviderProbeResult {
  provider_id: string;
  reachable: boolean;
  status_code: number | null;
  discovered_models: string[];
  message: string;
}

export interface DiscoveredModelInfo {
  id: string;
  name: string;
  context_length: number | null;
  supports_vision: boolean | null;
  supports_tools: boolean | null;
  supports_streaming: boolean | null;
  supports_chat?: boolean | null;
  pricing_input_per_m: number | null;
  pricing_output_per_m: number | null;
  inference_providers: string[];
  owned_by: string | null;
}

export interface ModelDiscoveryResult {
  provider_id: string;
  endpoint: string;
  reachable: boolean;
  status_code: number | null;
  models: DiscoveredModelInfo[];
  message: string;
}

export type VisionExecutionMode = "guide" | "dry_run" | "act" | "background";

export interface VisionMonitorInfo {
  id: string;
  name: string;
  rect: { x: number; y: number; width: number; height: number };
  work_area: { x: number; y: number; width: number; height: number };
  is_primary: boolean;
  scale_factor: number;
}

export interface GatedCaptureReply {
  frame_id: number;
  captured_at_ms: number;
  width: number;
  height: number;
  orig_width: number;
  orig_height: number;
  scale_x: number;
  scale_y: number;
  monitor_id: string | null;
  active_window_title: string | null;
  hud_excluded: boolean;
  redacted_count: number;
  byte_len: number;
  changed: boolean;
  data_url: string | null;
}

export interface DesktopPlanStep {
  index: number;
  description: string;
  action_kind: string;
  target_app: string | null;
  risk_level: "low" | "medium" | "high" | "critical";
  requires_confirmation: boolean;
  reason: string;
}

export interface DesktopPlan {
  task_id: string;
  objective: string;
  mode: VisionExecutionMode;
  target_apps: string[];
  steps: DesktopPlanStep[];
  requires_any_confirmation: boolean;
  background_available: boolean;
  background_note: string;
}

export interface VisionModeResult {
  task_id: string;
  mode: VisionExecutionMode;
  status: string;
  summary: string;
  actions_executed: number;
  plan: DesktopPlan | null;
  observation: VisionObservation | null;
  task_result: Record<string, unknown> | null;
  background_available: boolean;
  background_fallback_mode: VisionExecutionMode | null;
  error: string | null;
}

export interface CommandBarPosition {
  x: number;
  y: number;
}

export interface VoiceSettings {
  enabled: boolean;
  microphone_name: string | null;
  input_language: string;
  output_language: string;
  stt_engine: string;
  whisper_model: string;
  stt_endpoint: string;
  tts_engine: string;
  tts_voice: string | null;
  speech_rate: number;
  volume: number;
  ptt_shortcut: string;
  hands_free_enabled: boolean;
  wake_word_enabled: boolean;
  wake_phrase: string;
  vad_sensitivity: number;
  auto_submit: boolean;
  privacy_mode: string;
}

export interface VoiceDeviceInfo {
  name: string;
  is_default: boolean;
}

export interface VoiceTtsVoice {
  name: string;
  language: string;
  engine: string;
}

export interface VoiceStatus {
  enabled: boolean;
  state: string;
  recording: boolean;
  speaking: boolean;
  hands_free_active: boolean;
  wake_word_active: boolean;
  cloud_stt_active: boolean;
  local_whisper_available: boolean;
  local_piper_available: boolean;
  windows_sapi_available: boolean;
  native_mic_available: boolean;
  last_transcript: string | null;
  last_spoken: string | null;
  last_error: string | null;
  settings: VoiceSettings;
}

export interface VoiceStopResult {
  duration_ms: number;
  sample_count: number;
  transcript: string | null;
  engine_used: string;
  used_cloud: boolean;
  error: string | null;
}

export interface VoiceIntentResult {
  category: string;
  action: string;
  cleaned_text: string;
  target_app: string | null;
  requested_agents: string[];
  model_hint: string | null;
  deterministic: boolean;
  requires_confirmation: boolean;
  speech_rate_delta: number | null;
}

export interface VoiceCommandOutcome {
  intent: VoiceIntentResult;
  handled: boolean;
  routed_to: string;
  message: string;
  spoken_feedback: string | null;
  navigate_to: string | null;
  prompt_to_dispatch: string | null;
  vision_mode: string | null;
  cancelled_executions: number;
}

export interface VoiceEventPayload {
  state?: string;
  level?: number;
  speech_ended?: boolean;
  error?: string;
}

export interface AgentRoleProfile {
  id: string;
  name: string;
  role: string;
  provider: string;
  model: string;
  api_key_ref: string | null;
  temperature: number;
  context_budget: number;
  output_budget: number;
  tool_permissions: string[];
  mcp_permissions: string[];
  max_retries: number;
  fallback_models: string[];
}

export interface ProviderStatus {
  id: string;
  name: string;
  description: string;
  env_var: string;
  configured: boolean;
  local: boolean;
  default_model: string;
  selected_model?: string | null;
  manual_models?: string[];
  shadowed_builtin?: boolean;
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
  provider_selected_models?: Record<string, string>;
  manual_models?: Record<string, string[]>;
  active_conversation_id?: string | null;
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

// =====================================================================
// ALPHA MEMORY TYPES
// =====================================================================

export type MemoryCategory = "project" | "semantic" | "episodic" | "agent" | "preference";
export type MemoryScope = "project" | "global" | "agent";
export type MemorySearchMode = "hybrid" | "vector" | "keyword" | "graph";

export interface MemoryEmbeddingSpaceSummary {
  model_id: string;
  dimensions: number;
  vector_count: number;
}

export interface MemoryStorageStats {
  db_path: string;
  schema_version: number;
  db_size_bytes: number;
  wal_size_bytes: number;
  total_projects: number;
  total_collections: number;
  total_items: number;
  active_items: number;
  total_vectors: number;
  total_graph_nodes: number;
  total_graph_edges: number;
  category_counts: Record<string, number>;
  embedding_models: MemoryEmbeddingSpaceSummary[];
  integrity_ok: boolean;
  fts5_enabled: boolean;
}

export interface MemoryProjectIndex {
  id: string;
  name: string;
  root_path: string;
  repo_revision: string | null;
  languages: string[];
  frameworks: string[];
  indexed_files: number;
  chunk_count: number;
  vector_count: number;
  graph_node_count: number;
  graph_edge_count: number;
  last_indexed_at: string | null;
  last_job_status: string | null;
}

export interface MemoryCollection {
  id: string;
  project_id: string | null;
  name: string;
  category: MemoryCategory;
  embedding_provider: string;
  embedding_model: string;
  embedding_dims: number | null;
  status: string;
  chunk_count: number;
  vector_count: number;
  created_at: string;
  updated_at: string;
}

export interface MemoryItem {
  id: string;
  project_id: string | null;
  collection_id: string;
  category: MemoryCategory;
  scope: MemoryScope;
  agent_id: string | null;
  agent_role: string | null;
  title: string;
  content: string;
  source_path: string | null;
  symbol_name: string | null;
  language: string | null;
  line_start: number | null;
  line_end: number | null;
  repo_revision: string | null;
  content_hash: string;
  chunk_type: string;
  trust: "high" | "medium" | "low";
  user_approved: boolean;
  active: boolean;
  has_embedding: boolean;
  embedding_model: string | null;
  embedding_dims: number | null;
  created_at: string;
  updated_at: string;
  access_count: number;
  redacted: boolean;
}

export interface MemoryEvidenceCitation {
  memory_id: string;
  project_id: string | null;
  source_path: string | null;
  symbol_name: string | null;
  language: string | null;
  line_start: number | null;
  line_end: number | null;
  repo_revision: string | null;
  content_hash: string;
  excerpt: string;
}

export interface MemorySearchHit {
  item: MemoryItem;
  citation: MemoryEvidenceCitation;
  score: number;
  semantic_score: number | null;
  lexical_score: number | null;
  graph_score: number | null;
  match_source: string;
}

export interface MemorySearchResponse {
  query: string;
  mode_used: MemorySearchMode;
  hits: MemorySearchHit[];
  vector_search_available: boolean;
  active_embedding_model: string | null;
  skipped_dimension_mismatches: number;
  warnings: string[];
  elapsed_ms: number;
}

export interface MemoryExclusionRule {
  id: string;
  project_id: string | null;
  pattern: string;
  reason: string;
  built_in: boolean;
}

export interface MemoryPrivacySettings {
  local_only: boolean;
  allow_remote_embeddings: boolean;
  store_episodic: boolean;
  store_preferences_explicit_only: boolean;
  max_storage_mb: number;
  retention_days: number;
  redact_secrets: boolean;
  max_concurrent_workers: number;
}

export interface MemoryKnowledgeNode {
  id: string;
  project_id: string;
  kind: string;
  name: string;
  path: string | null;
  symbol: string | null;
  updated_at: string;
}

export interface MemoryKnowledgeEdge {
  id: string;
  project_id: string;
  from_node: string;
  to_node: string;
  relation: string;
  weight: number;
  evidence_path: string | null;
  evidence_line: number | null;
}

export interface MemoryGraphSnapshot {
  project_id: string;
  nodes: MemoryKnowledgeNode[];
  edges: MemoryKnowledgeEdge[];
}

export interface MemoryIngestReport {
  job_id: string;
  project_id: string;
  status: string;
  files_scanned: number;
  files_indexed: number;
  files_unchanged: number;
  files_removed: number;
  files_failed: number;
  chunks_written: number;
  chunks_deduplicated: number;
  vectors_written: number;
  secrets_redacted_count: number;
  graph_nodes_written: number;
  graph_edges_written: number;
  warnings: string[];
}

// =====================================================================
// ALPHA VISION 2.0 PERCEPTION TYPES
// =====================================================================

export interface VisionOcrBlock {
  text: string;
  bbox: { x: number; y: number; width: number; height: number };
  confidence: number;
  line_group: number;
}

export interface VisionDetectedElement {
  id: string;
  kind: string;
  label: string;
  source: string;
  bbox: { x: number; y: number; width: number; height: number };
  confidence: number;
  interactable: boolean;
  value: string | null;
}

export interface VisionObservation {
  frame_id: number | null;
  timestamp_ms: number;
  scale_factor: number;
  summary: string;
  ocr: {
    engine: string;
    available: boolean;
    status_message: string;
    blocks: VisionOcrBlock[];
    full_text: string;
    elapsed_ms: number;
  };
  accessibility: {
    engine: string;
    available: boolean;
    status_message: string;
    window_title: string | null;
    flat_count: number;
    root: Record<string, unknown> | null;
    elapsed_ms: number;
  };
  ui_elements: VisionDetectedElement[];
}

export interface VisionFrameHistoryEntry {
  frame_id: number;
  timestamp_ms: number;
  width: number;
  height: number;
  mime_type: string;
  byte_len: number;
  active_window_title: string | null;
  scale_factor: number;
}

export interface VisionWindowSnapshot {
  id: number;
  title: string;
  pid: number;
  rect: { x: number; y: number; width: number; height: number };
  is_visible: boolean;
  is_minimized: boolean;
  is_foreground: boolean;
}

export interface FrameSnapshotEntry {
  frame_id: number;
  captured_at_ms: number;
  width: number;
  height: number;
  orig_width: number;
  orig_height: number;
  scale_x: number;
  scale_y: number;
  monitor_id: string | null;
  active_window_title: string | null;
  byte_len: number;
  data_url: string;
}

export interface VisionTimelineEntry {
  id: string;
  execution_id: string;
  timestamp_ms: number;
  mode: string;
  stage: string;
  status: string;
  provider_id: string | null;
  model_id: string | null;
  active_window: string | null;
  instruction: string;
  summary: string;
  actions_executed: number;
  approval_state: string;
  verification_result: string | null;
  error: string | null;
  duration_ms: number;
}

export interface GroundedCandidate {
  id: string;
  label: string;
  kind: string;
  source: string;
  confidence: number;
  score: number;
  interactable: boolean;
  bbox: { x: number; y: number; width: number; height: number };
  reason: string;
  recommended_strategy: string;
}

export interface GroundingResult {
  query: string;
  frame_id: number;
  captured_at_ms: number;
  active_window_title: string | null;
  fresh: boolean;
  total_elements_inspected: number;
  candidates: GroundedCandidate[];
  ambiguous: boolean;
  recommendation: string;
  ocr_engine: string;
  ocr_available: boolean;
  a11y_available: boolean;
}

export interface VisionAnalysisReply {
  ok: boolean;
  execution_id: string;
  provider_id: string;
  model_id: string;
  frame_id: number | null;
  active_window_title: string | null;
  capability_mismatch: boolean;
  suggested_alternatives: string[];
  analysis: string | null;
  error: string | null;
  endpoint_path: string | null;
  duration_ms: number;
}

// =====================================================================
// PROJECT -> PRODUCT TYPES
// =====================================================================

export type IntakeMode =
  | "existing_repository"
  | "existing_local_project"
  | "new_product_idea"
  | "modernization";

export type QualityGateKind =
  | "requirements_review"
  | "architecture_review"
  | "implementation"
  | "compile_and_type_check"
  | "unit_tests"
  | "integration_tests"
  | "security_checks"
  | "ux_verification"
  | "code_review"
  | "acceptance_criteria";

export type QualityGateState = "pending" | "passed" | "failed" | "skipped_not_applicable";

export interface GroundedStatement {
  statement: string;
  source:
    | { kind: "repository_fact"; path: string; line: number | null; excerpt: string }
    | { kind: "proposed_improvement"; rationale: string };
}

export interface ProductRoadmapItem {
  id: string;
  track: string;
  title: string;
  objective: string;
  user_value: string;
  priority: number;
  dependencies: string[];
  file_scope: string[];
  technical_scope: string;
  acceptance_criteria: string[];
  test_strategy: string;
  risk: string;
  complexity: string;
  approved: boolean;
  status: string;
  owner_role: string;
  quality_gates: {
    kind: QualityGateKind;
    state: QualityGateState;
    evidence: string | null;
    updated_at: string | null;
  }[];
  vision_verification: {
    task_id: string;
    passed: boolean;
    summary: string;
    pixel_diff_ratio: number;
    unexpected_dialog_detected: boolean;
    verified_at: string;
  } | null;
}

export interface ProductHealthMetric {
  name: string;
  score_pct: number | null;
  numerator: number;
  denominator: number;
  formula_explanation: string;
  status: string;
}

export interface ProductWorkspaceState {
  project_id: string;
  intake_mode: IntakeMode;
  idea_summary: string | null;
  discovery: {
    project_name: string;
    root_path: string;
    repo_revision: string | null;
    detected_version: string | null;
    languages: string[];
    frameworks: string[];
    manifests: string[];
    entry_points: string[];
    api_files: string[];
    schema_files: string[];
    auth_files: string[];
    test_files: string[];
    doc_files: string[];
    ci_and_deploy_files: string[];
    license_files: string[];
    build_scripts: string[];
    test_scripts: string[];
    source_file_count: number;
    debt_markers: { path: string; line: number; marker: string; text: string }[];
    exists_summary: string[];
    incomplete_summary: string[];
    missing_summary: string[];
  };
  definition: {
    product_name: string;
    purpose: GroundedStatement;
    problem_statement: GroundedStatement;
    main_capabilities: GroundedStatement[];
    product_risks: GroundedStatement[];
    security_requirements: GroundedStatement[];
  };
  architecture: {
    system_overview: GroundedStatement;
    components: GroundedStatement[];
    data_architecture: GroundedStatement[];
    api_design: GroundedStatement[];
    auth_design: GroundedStatement;
    deployment_architecture: GroundedStatement;
    architectural_debt: GroundedStatement[];
  };
  roadmap: {
    items: ProductRoadmapItem[];
    last_updated: string;
  };
  release: {
    version_detected: string | null;
    build_scripts_present: boolean;
    test_scripts_present: boolean;
    manifest_present: boolean;
    license_present: boolean;
    changelog_present: boolean;
    readme_present: boolean;
    ci_present: boolean;
    signing_ready: boolean;
    checksums: { path: string; sha256: string; size_bytes: number }[];
    blockers: string[];
    completed_features: number;
    total_features: number;
    requires_human_approval: boolean;
    ready_for_human_signoff: boolean;
  };
  health: {
    project_id: string;
    product_name: string;
    metrics: ProductHealthMetric[];
    overall_note: string;
    calculated_at: string;
  };
  generated_docs: Record<string, string>;
  updated_at: string;
}

// --- ALPHA VISION: JARVIS MODE UNIFIED SESSION ---
export type JarvisState =
  | "IDLE"
  | "LISTENING"
  | "TRANSCRIBING"
  | "UNDERSTANDING"
  | "THINKING"
  | "OBSERVING"
  | "PLANNING"
  | "WAITING_FOR_APPROVAL"
  | "EXECUTING"
  | "VERIFYING"
  | "SPEAKING"
  | "INTERRUPTED"
  | "COMPLETED"
  | "ERROR";

export type ResponseModality = "auto" | "voice_subtitles" | "text_only";

export type JarvisSessionMode = "idle" | "push_to_talk" | "conversation";

export interface JarvisPendingApproval {
  id: string;
  kind: string;
  title: string;
  reason: string;
  original_input: string;
  input_modality: string;
  task_id: string | null;
  ticket_id: number | null;
  created_at_ms: number;
}

export interface JarvisSnapshot {
  state: JarvisState;
  session_mode: JarvisSessionMode;
  response_modality: ResponseModality;
  conversation_id: string;
  turn_generation: number;
  active_execution_id: string | null;
  current_task: string | null;
  active_window_title: string | null;
  last_app_launched: string | null;
  last_observation_frame_id: number | null;
  vision_provider_id: string | null;
  vision_model_id: string | null;
  reasoning_provider_id: string | null;
  reasoning_model_id: string | null;
  user_subtitle: string;
  user_subtitle_final: boolean;
  assistant_subtitle: string;
  subtitle_index: number;
  subtitle_total: number;
  last_input_modality: string;
  last_error: string | null;
  pending_approval: JarvisPendingApproval | null;
  updated_at_ms: number;
}

export interface JarvisInputReply {
  ok: boolean;
  turn_generation: number;
  conversation_id: string;
  handled_locally: boolean;
  execution_id: string | null;
  spoken: boolean;
  assistant_text: string | null;
  speech_error: string | null;
  snapshot: JarvisSnapshot;
}

// --- OFFICIAL OPENCODE ACP EXTERNAL AGENT ---
export type OpenCodeConnectionState =
  | "disconnected"
  | "connecting"
  | "connected"
  | "running"
  | "error";

export interface OpenCodeInstallInfo {
  installed: boolean;
  binary_path: string | null;
  version: string | null;
  install_guidance: string[];
  docs_url: string;
}

export interface OpenCodeAuthMethod {
  id: string;
  name: string;
  description: string | null;
}

export interface OpenCodeModelOption {
  id: string;
  name: string;
  description: string | null;
  source: string;
}

export interface OpenCodeCapabilities {
  protocol_version: number | null;
  load_session: boolean;
  prompt_capabilities: Record<string, unknown>;
  agent_name: string | null;
  agent_version: string | null;
}

export interface OpenCodePermissionOption {
  option_id: string;
  name: string;
  kind: string;
}

export interface OpenCodePermissionRequest {
  request_id: string;
  session_id: string;
  title: string;
  tool_kind: string | null;
  summary: string;
  options: OpenCodePermissionOption[];
  created_at_ms: number;
}

export interface OpenCodeToolActivity {
  id: string;
  title: string;
  kind: string | null;
  status: string;
  detail: string | null;
  timestamp_ms: number;
}

export interface OpenCodeStatusSnapshot {
  enabled: boolean;
  install: OpenCodeInstallInfo;
  connection_state: OpenCodeConnectionState;
  auth_status: string;
  auth_methods: OpenCodeAuthMethod[];
  auth_note: string | null;
  capabilities: OpenCodeCapabilities;
  model_config_option_id: string | null;
  available_models: OpenCodeModelOption[];
  selected_model: string | null;
  active_session_id: string | null;
  active_alpha_conversation_id: string | null;
  active_cwd: string | null;
  current_task: string | null;
  pending_permissions: OpenCodePermissionRequest[];
  recent_tools: OpenCodeToolActivity[];
  stderr_tail: string[];
  last_error: string | null;
  inference_owner: string;
  updated_at_ms: number;
}

export interface OpenCodeStreamEvent {
  kind: string;
  session_id: string | null;
  text: string | null;
  tool: OpenCodeToolActivity | null;
  permission: OpenCodePermissionRequest | null;
  payload: unknown;
  timestamp_ms: number;
}

// --- CHAT ORCHESTRATION & PER-CONVERSATION MODEL BINDINGS ---
export type AssignmentMode = "single" | "per_agent" | "auto";

export type OrchestrationPreset = "minimal" | "standard" | "full" | "custom";

export interface OrchestrationRecentModel {
  provider_id: string;
  model_id: string;
  used_at_ms: number;
}

export interface ConversationModelBinding {
  provider_id: string;
  model_id: string;
  orchestrator_provider_id: string | null;
  orchestrator_model_id: string | null;
}

export interface OrchestrationConfig {
  orchestrator_provider_id: string | null;
  orchestrator_model_id: string | null;
  assignment_mode: AssignmentMode;
  preset: OrchestrationPreset | string;
  disabled_agent_ids: string[];
  favorite_models: string[];
  recent_models: OrchestrationRecentModel[];
  conversation_models: Record<string, ConversationModelBinding>;
}

// --- LOCAL OLLAMA DUAL-MODEL RUNTIME & SKYDIVE COMPUTER-USE ---
export interface OllamaConfig {
  endpoint: string;
  vision_model: string;
  reasoning_model: string;
  dual_model_mode: boolean;
  max_context_tokens: number;
  idle_unload_secs: number;
  inference_timeout_secs: number;
  local_only_enforced: boolean;
  max_image_width: number;
}

export interface OllamaModelTag {
  name: string;
  size_bytes: number;
  modified_at: string | null;
  parameter_size: string | null;
  quantization_level: string | null;
  family: string | null;
  supports_vision_hint: boolean;
}

export interface OllamaRunningModel {
  name: string;
  size_bytes: number;
  size_vram_bytes: number;
  context_length: number | null;
  expires_at: string | null;
}

export interface GpuMemoryInfo {
  name: string;
  total_mb: number;
  used_mb: number;
  free_mb: number;
}

export interface HostResourceSnapshot {
  total_ram_mb: number;
  available_ram_mb: number;
  gpu: GpuMemoryInfo | null;
  dual_model_recommended: boolean;
}

export interface OllamaRuntimeStatus {
  reachable: boolean;
  endpoint: string;
  version: string | null;
  error: string | null;
  installed_models: OllamaModelTag[];
  running_models: OllamaRunningModel[];
  vision_model_installed: boolean;
  reasoning_model_installed: boolean;
  config: OllamaConfig;
  resources: HostResourceSnapshot;
}

export interface OllamaChatMessage {
  role: string;
  content: string;
  images?: string[];
}

export interface OllamaChatResponse {
  ok: boolean;
  model: string;
  content: string;
  done_reason: string | null;
  prompt_eval_count: number;
  eval_count: number;
  duration_ms: number;
  cancelled: boolean;
  error: string | null;
}

export interface UnifiedElement {
  element_id: string;
  type: string;
  name: string;
  text: string;
  bounds: { x: number; y: number; width: number; height: number };
  confidence: number;
  source: "uia" | "ocr" | "vision" | string;
  enabled: boolean;
  visible: boolean;
}

export interface UnifiedObservation {
  frame_id: number | null;
  timestamp_ms: number;
  active_window: VisionWindowSnapshot | null;
  visible_windows: VisionWindowSnapshot[];
  screen_width: number;
  screen_height: number;
  ocr_engine: string;
  ocr_available: boolean;
  ocr_text_preview: string;
  a11y_engine: string;
  a11y_available: boolean;
  elements: UnifiedElement[];
  screenshot_data_url: string | null;
  summary: string;
}

export interface DiscoveredApp {
  id: string;
  name: string;
  executable: string;
  installed: boolean;
  path: string | null;
  safe_auto_launch: boolean;
}

export interface ActionExecutionRecord {
  execution_id: string;
  action_id: string;
  type: string;
  target: unknown;
  parameters: unknown;
  timestamp_ms: number;
  timeout_ms: number;
  result: string;
  verification_state: string;
  frame_diff_ratio: number | null;
  model_used: string | null;
  risk_level: string;
}

export interface PendingStepApproval {
  approval_id: string;
  execution_id: string;
  action_id: string;
  summary: string;
  reason: string;
  risk_level: string;
  action: unknown;
  created_at_ms: number;
}

export interface ComputerUseTaskRecord {
  execution_id: string;
  conversation_id: string;
  goal: string;
  status: string;
  current_activity: string;
  plan_steps: string[];
  completed_steps: string[];
  failed_steps: string[];
  iterations: number;
  tool_calls: number;
  vision_model: string;
  reasoning_model: string;
  active_window: string | null;
  actions: ActionExecutionRecord[];
  pending_approval: PendingStepApproval | null;
  final_summary: string | null;
  error: string | null;
  started_at_ms: number;
  completed_at_ms: number | null;
}

export interface ComputerUseEvent {
  execution_id: string;
  conversation_id: string;
  kind: string;
  activity: string;
  status: string;
  iteration: number;
  tool_calls: number;
  active_window: string | null;
  action: ActionExecutionRecord | null;
  pending_approval: PendingStepApproval | null;
  message: string | null;
  timestamp_ms: number;
}


// =====================================================================
// TUI -> DESKTOP SHARED DAEMON & PARITY TYPES
// =====================================================================

export interface DaemonSessionEvent {
  session_id: string;
  event_type: string;
  turn_id: number | null;
  runtime_generation: string | null;
  payload: Record<string, unknown>;
}

export interface SharedSessionSummary {
  id: string;
  title: string;
  working_dir: string | null;
  provider: string | null;
  model: string | null;
  created_at: string | null;
  updated_at: string | null;
  last_active_at: string | null;
  status: string;
  saved: boolean;
  archived: boolean;
  is_live: boolean;
  is_attached: boolean;
  message_count: number;
  short_name: string | null;
  parent_id: string | null;
}

export interface DaemonSessionSnapshot {
  session_id: string;
  title: string | null;
  working_dir: string | null;
  provider: string | null;
  model: string | null;
  reasoning_effort: string | null;
  service_tier: string | null;
  transport: string | null;
  compaction_mode: string | null;
  context_cap: number | null;
  effective_budget: number | null;
  is_processing: boolean;
  connected: boolean;
  memory_enabled: boolean | null;
  swarm_enabled: boolean | null;
  autoreview_enabled: boolean | null;
  autojudge_enabled: boolean | null;
  agent_models: Record<string, string>;
  todos: Record<string, unknown> | null;
  side_panel: Record<string, unknown> | null;
  mcp_status: Record<string, unknown> | null;
  last_tokens: Record<string, unknown> | null;
  queued_interrupts: Record<string, unknown>[];
  swarm_members: Record<string, unknown> | null;
  swarm_plan: Record<string, unknown> | null;
  last_error: string | null;
  last_status_detail?: string | null;
}

export interface AttachSessionResult {
  session_id: string;
  snapshot: DaemonSessionSnapshot;
  history: Record<string, unknown>;
  model_catalog: Record<string, unknown> | null;
  tools: Record<string, unknown>[];
}

export interface DaemonToolCard {
  id: string;
  name: string;
  input: string;
  output: string;
  error?: string | null;
  status: "starting" | "running" | "done" | "error";
}

export type ResponseLifecycleState =
  | "idle"
  | "queued"
  | "starting"
  | "streaming"
  | "executing_tools"
  | "finalizing"
  | "completed"
  | "failed"
  | "cancelled";

export interface DaemonChatItem {
  id: string;
  role: "user" | "assistant" | "command" | "shell" | "system";
  content: string;
  turnId?: number | null;
  reasoning?: string;
  reasoningDone?: boolean;
  tools?: DaemonToolCard[];
  images?: { media_type?: string; data?: string; label?: string }[];
  title?: string;
  command?: string;
  ok?: boolean;
  timestamp?: string;
  source?: "local" | "peer_tui" | "daemon";
}

export interface AlphaConfigSnapshot {
  path: string;
  exists: boolean;
  memory: boolean;
  swarm: boolean;
  auto_poke: boolean;
  autoreview: boolean;
  autojudge: boolean;
  compaction_mode: string;
  anthropic_cache_ttl_1h: boolean;
  default_provider: string;
  default_model: string;
  theme: string;
  diff_mode: string;
  queue_mode: string;
  show_thinking: boolean;
  tool_call_details: boolean;
  latex_rendering: string;
  swarm_model: string;
  autoreview_model: string;
  autojudge_model: string;
  memory_model: string;
  raw_sections: Record<string, Record<string, string>>;
}

export interface ConfigPatchEntry {
  section: string;
  key: string;
  value: string;
}

export interface DiscoveredSkill {
  name: string;
  description: string;
  scope: "workspace" | "global" | string;
  source: string;
  path: string;
  allowed_tools: string[];
}

export interface SlashCommandDef {
  name: string;
  aliases: string[];
  category: string;
  args_hint: string;
  description: string;
  execution_kind: string;
  requires_daemon: boolean;
}

export interface UiActionHint {
  action: string;
  target?: string | null;
  payload?: Record<string, unknown> | null;
}

export interface SlashCommandOutcome {
  handled: boolean;
  ok: boolean;
  command: string;
  kind: string;
  title: string;
  message: string;
  data?: unknown;
  ui_action?: UiActionHint | null;
}

export interface GitChangedFile {
  path: string;
  index_status: string;
  worktree_status: string;
  staged: boolean;
  unstaged: boolean;
}

export interface GitDiffSnapshot {
  branch: string;
  status_lines: string[];
  files: GitChangedFile[];
  diff: string;
  recent_commits: string[];
}

export interface GitBranchList {
  current: string;
  local: string[];
  remote: string[];
}

export interface GitWorktreeEntry {
  path: string;
  head: string;
  branch: string;
  bare: boolean;
}

export interface WorkspaceSearchHit {
  path: string;
  line_number: number;
  line_text: string;
}

export interface CliProviderIntegrationStatus {
  id: string;
  name: string;
  cli_label: string;
  installed: boolean;
  executable_path: string | null;
  version?: string | null;
  protocol?: string | null;
  authenticated: boolean;
  auth_state?: "authenticated" | "unauthenticated" | "unknown" | string | null;
  auth_detail: string;
  auth_hint?: string | null;
  connected: boolean;
  active_for_session: boolean;
  active_session_id: string | null;
  active_model: string | null;
  is_processing: boolean;
  last_error: string | null;
  raw_status_line: string | null;
  supports_reasoning?: boolean;
  supports_tools?: boolean;
  supports_streaming?: boolean;
  supports_resume?: boolean;
}

export interface CliIntegrationsSnapshot {
  alpha_installed: boolean;
  alpha_path: string | null;
  daemon_connected: boolean;
  active_session_id: string | null;
  active_provider: string | null;
  active_model: string | null;
  providers: CliProviderIntegrationStatus[];
}

export type PermissionPreset =
  | "plan_only"
  | "ask_before_actions"
  | "allow_selected_access"
  | "full_control";

export type PermissionCapability =
  | "workspace_read"
  | "workspace_write"
  | "file_deletion"
  | "terminal_execution"
  | "git_operations"
  | "network_access"
  | "browser_interaction"
  | "dependency_installation"
  | "environment_variable_access"
  | "external_tool_execution";

export type CapabilityRule = "allow" | "ask" | "deny";
export type PermissionScope = "global" | "workspace" | "session";
export type RiskTier = "low" | "medium" | "high" | "critical";

export interface PermissionPolicy {
  preset: PermissionPreset;
  rules: Record<PermissionCapability, CapabilityRule>;
  full_control_confirmed: boolean;
  version: number;
}

export interface PermissionApprovalRequest {
  request_id: string;
  session_id: string;
  agent_id: string;
  workspace_id: string | null;
  capability: PermissionCapability;
  action: string;
  target: string;
  reason: string;
  risk_level: RiskTier;
  destructive: boolean;
  created_at_ms: number;
}

export interface PermissionAuditEntry {
  id: string;
  timestamp_ms: number;
  session_id: string;
  agent_id: string;
  workspace_id: string | null;
  capability: PermissionCapability;
  action: string;
  target: string;
  reason: string;
  decision: "allow" | "ask" | "deny" | "blocked_baseline";
  decided_by: string;
}

export interface PermissionStateSnapshot {
  global: PermissionPolicy;
  workspace_id: string | null;
  workspace: PermissionPolicy | null;
  session_id: string | null;
  session: PermissionPolicy | null;
  effective: PermissionPolicy;
  pending_approvals: PermissionApprovalRequest[];
  session_grants: PermissionCapability[];
  workspace_grants: PermissionCapability[];
}

export interface ConnectedSwarmAgent {
  id: string;
  display_name: string;
  transport: string;
  provider_id: string;
  available: boolean;
  detail: string;
}

export interface SwarmTaskNode {
  id: string;
  title: string;
  role: string;
  assigned_agent_id: string;
  assigned_agent_name: string;
  depends_on: string[];
  target_files: string[];
  status: "pending" | "running" | "retrying" | "completed" | "failed" | "cancelled" | "skipped";
  attempts: number;
  effective_preset: string;
  output_preview: string;
  error: string | null;
  started_at_ms: number | null;
  finished_at_ms: number | null;
}

export interface SwarmFileConflict {
  path: string;
  holder_task_id: string;
  contender_task_id: string;
  resolution: string;
}

export interface SwarmOrchestratorRun {
  run_id: string;
  session_id: string;
  workspace_id: string | null;
  prompt: string;
  status: string;
  inherited_preset: PermissionPreset;
  connected_agents: ConnectedSwarmAgent[];
  tasks: SwarmTaskNode[];
  file_conflicts: SwarmFileConflict[];
  events: string[];
  final_summary: string | null;
  error: string | null;
  created_at_ms: number;
  updated_at_ms: number;
}

export type InspectorTab = "todos" | "tools" | "diff" | "swarm" | "context" | "side_panel";

export interface PerChatModelSelection {
  provider: string;
  model: string;
  api_method: string;
  detail: string;
  alpha_swarm: boolean;
  context_window: number | null;
  capabilities: string[];
  updated_at: string;
}

export interface CliRuntimeDiscovery {
  id: string;
  display_name: string;
  tier: "P0" | "P1" | "P2";
  protocol: "acp" | "stream_json" | "oauth_daemon" | "cli_args";
  installed: boolean;
  executable_path: string | null;
  version?: string | null;
  auth_state?: "authenticated" | "unauthenticated" | "unknown";
  auth_detail?: string;
  env_override: string | null;
  daemon_provider_key: string | null;
  auth_hint: string;
  install_hint: string;
  supports_session_resume: boolean;
  supports_streaming: boolean;
  supports_tool_events: boolean;
  supports_model_discovery: boolean;
  supports_reasoning?: boolean;
  supports_tool_execution?: boolean;
  execution_integrated: boolean;
  status_label: string;
}

export interface VisionCaptureStats {
  running: boolean;
  backend: string;
  fallback_active: boolean;
  current_fps: number;
  monitor_index: number;
  monitor_count: number;
  recreate_count: number;
  timeout_count: number;
  access_lost_count: number;
  session_unavailable_count: number;
  last_dirty_rect_count: number;
  last_move_rect_count: number;
  last_coverage_ratio: number;
  last_error: string | null;
  resource_profile: "low_resource" | "balanced" | "high_performance" | string;
  buffer_reuses: number;
  frames_skipped_unchanged: number;
  disk_writes_bytes: number;
}

export interface VisionProviderOption {
  id: string;
  display_name: string;
  kind: "cli" | "local" | "api";
  tier: string;
  protocol: string;
  installed: boolean;
  available: boolean;
  requires_api_key: boolean;
  executable_path: string | null;
  status_label: string;
  auth_hint: string;
  install_hint: string;
  supports_model_discovery: boolean;
  supports_streaming: boolean;
  default_model: string | null;
}

export interface DiscoveredCliModel {
  id: string;
  name: string;
  is_default: boolean;
}

export interface ConversationWorkspaceMeta {
  conversation_id: string;
  seq: number;
  title: string;
  folder_name: string;
  folder_path: string;
  linked_workspace_path: string | null;
  provider_id: string | null;
  model_id: string | null;
  active_task_state: string;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface ConversationMemory {
  architecture: string;
  decisions: string[];
  relevant_files: string[];
  progress: string[];
  instructions: string[];
  constraints: string[];
  tasks: string[];
  summary: string;
  updated_at_ms: number;
}

export interface ConversationFileChange {
  path: string;
  status: "added" | "modified" | "deleted" | "renamed" | string;
  timestamp_ms: number;
  summary?: string | null;
  snapshot_before?: string | null;
  from_path?: string | null;
}

export interface WorkspaceFileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
}

export interface GitStatusFile {
  path: string;
  index_status: string;
  worktree_status: string;
  kind: "modified" | "added" | "deleted" | "renamed" | "untracked" | string;
  staged: boolean;
  orig_path?: string | null;
}

export interface GitRepoStatus {
  is_git_repo: boolean;
  branch: string;
  upstream: string | null;
  ahead: number;
  behind: number;
  remote_origin: string | null;
  files: GitStatusFile[];
}

export interface GitBranchInfo {
  name: string;
  is_current: boolean;
  upstream: string | null;
  is_remote: boolean;
}

export interface GitCommitItem {
  sha: string;
  message: string;
  author: string;
  date: string;
}

export interface GitHubAuthStatusEx {
  installed: boolean;
  authenticated: boolean;
  host: string;
  account: string | null;
  display_name?: string | null;
  avatar_url?: string | null;
  auth_method?: string | null;
  expired?: boolean;
  scopes: string[];
  message: string | null;
}

export interface VoiceCaptionEvent {
  speaker: "user" | "agent" | string;
  text: string;
  is_final: boolean;
  timestamp_ms: number;
}

export interface VisionMemoryItem {
  id: string;
  category: "preference" | "workflow" | "app_context" | "constraint" | "fact" | string;
  content: string;
  pinned: boolean;
  source: string;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface CliModelDiscoveryReply {
  runtime_id: string;
  ok: boolean;
  models: DiscoveredCliModel[];
  default_model: string | null;
  error: string | null;
}
