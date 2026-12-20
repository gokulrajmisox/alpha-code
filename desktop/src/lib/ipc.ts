import { invoke } from "@tauri-apps/api/core";
import type {
  ActivityEvent,
  AgentControlAction,
  AgentDetailSnapshot,
  AgentRoleProfile,
  AgentsSnapshot,
  AppSettings,
  AttachmentMetadata,
  CreateProjectInput,
  CustomProviderConfig,
  DaemonConnectionStatus,
  FileEntry,
  FileReadResult,
  ProjectRecord,
  PromptSubmission,
  PromptSubmitResult,
  ProviderProbeResult,
  ProviderRegistryEntry,
  RuntimeOverview,
  SaveSettingsInput,
  SwarmTrafficFeed,
  TestRunResult,
  VisionStatus,
  WorkspaceSnapshot,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

function requireTauri(): void {
  if (!isTauriRuntime()) {
    throw new Error(
      "ALPHA CODE desktop bridge is offline. Launch the app inside the Tauri desktop shell to connect to your local Rust backend."
    );
  }
}

export const alphaIpc = {
  async getRuntimeOverview(): Promise<RuntimeOverview> {
    if (!isTauriRuntime()) {
      return {
        connection: "offline",
        alpha_home_exists: false,
        alpha_home_path: "~/.alpha",
        alpha_binary_path: null,
        daemon_alive: false,
        active_daemon_count: 0,
        active_servers: [],
        configured_providers_count: 0,
        active_agent_count: 0,
        streaming_session_count: 0,
        platform_os: "browser",
        platform_arch: "preview",
        total_memory_gb: null,
        available_memory_gb: null,
        vision_reachable: false,
        vision_bind: "127.0.0.1:8791",
        onboarding_needed: false,
        notes: [
          "Opened outside the Tauri desktop shell. No local Rust backend is connected, so no project, agent, or screen data is fabricated.",
        ],
      };
    }
    return invoke<RuntimeOverview>("get_runtime_overview");
  },

  async listProjects(includeArchived = true): Promise<ProjectRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke<ProjectRecord[]>("list_projects", { includeArchived });
  },

  async createProject(input: CreateProjectInput): Promise<ProjectRecord> {
    requireTauri();
    return invoke<ProjectRecord>("create_project", { input });
  },

  async importProject(path: string, name?: string): Promise<ProjectRecord> {
    requireTauri();
    return invoke<ProjectRecord>("import_project", { path, name: name ?? null });
  },

  async updateProjectFlags(
    projectId: string,
    patch: { pinned?: boolean; archived?: boolean; status?: string }
  ): Promise<ProjectRecord> {
    requireTauri();
    return invoke<ProjectRecord>("update_project_flags", {
      projectId,
      pinned: patch.pinned ?? null,
      archived: patch.archived ?? null,
      status: patch.status ?? null,
    });
  },

  async removeProject(projectId: string): Promise<void> {
    requireTauri();
    return invoke<void>("remove_project", { projectId });
  },

  async getWorkspaceSnapshot(projectId: string): Promise<WorkspaceSnapshot> {
    requireTauri();
    return invoke<WorkspaceSnapshot>("get_workspace_snapshot", { projectId });
  },

  async listWorkspaceDir(projectId: string, relativePath: string): Promise<FileEntry[]> {
    requireTauri();
    return invoke<FileEntry[]>("list_workspace_dir", { projectId, relativePath });
  },

  async readWorkspaceFile(projectId: string, relativePath: string): Promise<FileReadResult> {
    requireTauri();
    return invoke<FileReadResult>("read_workspace_file", { projectId, relativePath });
  },

  async statAttachmentFiles(paths: string[]): Promise<AttachmentMetadata[]> {
    requireTauri();
    return invoke<AttachmentMetadata[]>("stat_attachment_files", { paths });
  },

  async runProjectTests(projectId: string, command?: string): Promise<TestRunResult> {
    requireTauri();
    return invoke<TestRunResult>("run_project_tests", { projectId, command: command ?? null });
  },

  async runWorkspaceCommand(projectId: string, command: string): Promise<TestRunResult> {
    requireTauri();
    return invoke<TestRunResult>("run_workspace_command", { projectId, command });
  },

  async submitPrompt(submission: PromptSubmission): Promise<PromptSubmitResult> {
    requireTauri();
    return invoke<PromptSubmitResult>("submit_prompt", { submission });
  },

  async stopSubmittedTask(taskId: string): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("stop_submitted_task", { taskId });
  },

  async startExecution(
    input: import("./types").StartExecutionInput
  ): Promise<import("./types").ExecutionRecord> {
    requireTauri();
    return invoke("start_execution", { input });
  },

  async cancelExecution(executionId: string): Promise<import("./types").ExecutionRecord> {
    requireTauri();
    return invoke("cancel_execution", { executionId });
  },

  async retryExecution(executionId: string): Promise<import("./types").ExecutionRecord> {
    requireTauri();
    return invoke("retry_execution", { executionId });
  },

  async continueExecution(
    executionId: string,
    followUp?: string
  ): Promise<import("./types").ExecutionRecord> {
    requireTauri();
    return invoke("continue_execution", { executionId, followUp: followUp ?? null });
  },

  async listExecutions(
    sessionId?: string | null,
    limit = 100
  ): Promise<import("./types").ExecutionRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke("list_executions", { sessionId: sessionId ?? null, limit });
  },

  async getExecutionDetail(executionId: string): Promise<import("./types").ExecutionDetail> {
    requireTauri();
    return invoke("get_execution_detail", { executionId });
  },

  async listExecutionSessions(
    limit = 50
  ): Promise<import("./types").ExecutionSessionSummary[]> {
    if (!isTauriRuntime()) return [];
    return invoke("list_execution_sessions", { limit });
  },

  async getAgentsSnapshot(): Promise<AgentsSnapshot> {
    if (!isTauriRuntime()) {
      return {
        connection: "offline",
        live_daemon: false,
        coordinator_session_id: null,
        daemon_error: "Browser preview — launch inside Tauri desktop shell to connect to daemon Named Pipe.",
        agents: [],
        tasks: [],
        swarms_loaded: 0,
        raw_events_count: 0,
        traffic: [],
        shared_context: [],
        plan_status: null,
      };
    }
    return invoke<AgentsSnapshot>("get_agents_snapshot");
  },

  async daemonStatus(): Promise<DaemonConnectionStatus> {
    if (!isTauriRuntime()) {
      return {
        connected: false,
        daemon_alive: false,
        server_name: null,
        server_id: null,
        server_version: null,
        pid: null,
        endpoint: null,
        socket_path: null,
        swarm_count: 0,
        coordinator_session_id: null,
        supported_task_actions: ["start", "wake", "resume", "retry", "reassign", "replace", "salvage"],
        unsupported_actions: ["pause"],
        last_error: "Browser preview — desktop bridge offline.",
        reconnect_attempts: 0,
      };
    }
    return invoke<DaemonConnectionStatus>("daemon_status");
  },

  async daemonReconnect(): Promise<DaemonConnectionStatus> {
    requireTauri();
    return invoke<DaemonConnectionStatus>("daemon_reconnect");
  },

  async getAgentDetail(agentId: string): Promise<AgentDetailSnapshot> {
    requireTauri();
    return invoke<AgentDetailSnapshot>("get_agent_detail", { agentId });
  },

  async controlAgent(
    agentId: string,
    action: AgentControlAction,
    note?: string,
    taskId?: string,
    force?: boolean
  ): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("control_agent", {
      agentId,
      action,
      note: note ?? null,
      taskId: taskId ?? null,
      force: force ?? false,
    });
  },

  async sendAgentMessage(
    toSession: string,
    message: string,
    delivery?: "notify" | "wake" | "interrupt",
    tldr?: string,
    toSwarm?: string
  ): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("send_agent_message", {
      toSession,
      message,
      delivery: delivery ?? "wake",
      tldr: tldr ?? null,
      toSwarm: toSwarm ?? null,
    });
  },

  async getSwarmTraffic(): Promise<SwarmTrafficFeed> {
    if (!isTauriRuntime()) {
      return { daemon_traffic: [], desktop_comm_log: [], combined_edges: [] };
    }
    return invoke<SwarmTrafficFeed>("get_swarm_traffic");
  },

  async listDaemonModels(): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke<Record<string, unknown>>("list_daemon_models");
  },

  async listProvidersRegistry(): Promise<ProviderRegistryEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke<ProviderRegistryEntry[]>("list_providers_registry");
  },

  async saveCustomProvider(config: CustomProviderConfig): Promise<ProviderRegistryEntry[]> {
    requireTauri();
    return invoke<ProviderRegistryEntry[]>("save_custom_provider", { config });
  },

  async removeCustomProvider(providerId: string): Promise<ProviderRegistryEntry[]> {
    requireTauri();
    return invoke<ProviderRegistryEntry[]>("remove_custom_provider", { providerId });
  },

  async probeProviderEndpoint(providerId: string): Promise<ProviderProbeResult> {
    requireTauri();
    return invoke<ProviderProbeResult>("probe_provider_endpoint", { providerId });
  },

  async discoverProviderModels(providerId: string): Promise<import("./types").ModelDiscoveryResult> {
    requireTauri();
    return invoke("discover_provider_models", { providerId });
  },

  // --- EMBEDDED ALPHA VISION & FLOATING COMMAND BAR ---
  async visionListMonitors(): Promise<import("./types").VisionMonitorInfo[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision_list_monitors");
  },

  async visionCaptureGated(
    monitorId?: string | null,
    force = false
  ): Promise<import("./types").GatedCaptureReply> {
    requireTauri();
    return invoke("vision_capture_gated", {
      monitorId: monitorId ?? null,
      force,
    });
  },

  async visionEmbeddedStatus(): Promise<Record<string, unknown> | null> {
    if (!isTauriRuntime()) return null;
    return invoke("vision_embedded_status");
  },

  async visionRunMode(
    mode: import("./types").VisionExecutionMode,
    objective: string,
    monitorId?: string | null,
    targetApp?: string | null,
    actions?: Record<string, unknown>[]
  ): Promise<import("./types").VisionModeResult> {
    requireTauri();
    return invoke("vision_run_mode", {
      mode,
      objective,
      monitorId: monitorId ?? null,
      targetApp: targetApp ?? null,
      actions: actions ?? null,
    });
  },

  async visionApprovePlan(
    taskId: string,
    monitorId?: string | null
  ): Promise<import("./types").VisionModeResult> {
    requireTauri();
    return invoke("vision_approve_plan", { taskId, monitorId: monitorId ?? null });
  },

  async visionTakeControl(reason?: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("vision_take_control", { reason: reason ?? null });
  },

  async visionEmbeddedAction(
    action: "pause" | "resume" | "stop" | "emergency_stop" | "reset" | "deny",
    reason?: string
  ): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("vision_embedded_action", { action, reason: reason ?? null });
  },

  async visionEmbeddedConfirm(ticketId: number, approved: boolean): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("vision_embedded_confirm", { ticketId, approved });
  },

  async visionEmbeddedSetProfile(profile: "read_only" | "approval_required" | "trusted"): Promise<string> {
    requireTauri();
    return invoke("vision_embedded_set_profile", { profile });
  },

  async visionListWindows(): Promise<import("./types").VisionWindowSnapshot[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision_list_windows");
  },

  async visionFrameHistory(): Promise<import("./types").FrameSnapshotEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision_frame_history");
  },

  async visionClearFrameHistory(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("vision_clear_frame_history");
  },

  async visionGroundTarget(
    query: string,
    monitorId?: string
  ): Promise<import("./types").GroundingResult> {
    requireTauri();
    return invoke("vision_ground_target", { query, monitorId: monitorId ?? null });
  },

  async visionAnalyzeScreen(input: {
    provider_id: string;
    model_id?: string | null;
    prompt: string;
    monitor_id?: string | null;
    frame_id?: number | null;
  }): Promise<import("./types").VisionAnalysisReply> {
    requireTauri();
    return invoke("vision_analyze_screen", {
      providerId: input.provider_id,
      modelId: input.model_id ?? null,
      prompt: input.prompt,
      monitorId: input.monitor_id ?? null,
      frameId: input.frame_id ?? null,
    });
  },

  async visionGetTimeline(opts?: {
    query?: string;
    modeFilter?: string;
    statusFilter?: string;
    limit?: number;
  }): Promise<import("./types").VisionTimelineEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision_get_timeline", {
      query: opts?.query ?? null,
      modeFilter: opts?.modeFilter ?? null,
      statusFilter: opts?.statusFilter ?? null,
      limit: opts?.limit ?? 80,
    });
  },

  async visionClearTimeline(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("vision_clear_timeline");
  },

  async toggleCommandBar(): Promise<boolean> {
    requireTauri();
    return invoke("toggle_command_bar");
  },

  async getCommandBarPosition(): Promise<import("./types").CommandBarPosition | null> {
    if (!isTauriRuntime()) return null;
    return invoke("get_command_bar_position");
  },

  async setCommandBarPosition(x: number, y: number): Promise<import("./types").CommandBarPosition> {
    requireTauri();
    return invoke("set_command_bar_position", { x, y });
  },

  async resizeCommandBar(height: number): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("resize_command_bar", { height });
  },

  async setCommandBarExpanded(expanded: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return expanded;
    return invoke("set_command_bar_expanded", { expanded });
  },

  async showCommandBar(): Promise<boolean> {
    requireTauri();
    return invoke("show_command_bar");
  },

  async hideCommandBar(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("hide_command_bar");
  },

  // --- CHAT ORCHESTRATION CONFIG, FAVORITES, RECENTS, CONVERSATION BINDINGS ---
  async getOrchestrationConfig(): Promise<import("./types").OrchestrationConfig> {
    if (!isTauriRuntime()) {
      return {
        orchestrator_provider_id: null,
        orchestrator_model_id: null,
        assignment_mode: "single",
        preset: "standard",
        disabled_agent_ids: [],
        favorite_models: [],
        recent_models: [],
        conversation_models: {},
      };
    }
    return invoke("get_orchestration_config");
  },

  async saveOrchestrationConfig(
    config: import("./types").OrchestrationConfig
  ): Promise<import("./types").OrchestrationConfig> {
    requireTauri();
    return invoke("save_orchestration_config", { config });
  },

  async toggleFavoriteModel(
    providerId: string,
    modelId: string
  ): Promise<import("./types").OrchestrationConfig> {
    requireTauri();
    return invoke("toggle_favorite_model", { providerId, modelId });
  },

  async recordRecentModel(
    providerId: string,
    modelId: string
  ): Promise<import("./types").OrchestrationConfig> {
    requireTauri();
    return invoke("record_recent_model", { providerId, modelId });
  },

  async setConversationModel(
    conversationId: string,
    providerId: string,
    modelId: string,
    orchestratorProviderId?: string | null,
    orchestratorModelId?: string | null
  ): Promise<import("./types").OrchestrationConfig> {
    requireTauri();
    return invoke("set_conversation_model", {
      conversationId,
      providerId,
      modelId,
      orchestratorProviderId: orchestratorProviderId ?? null,
      orchestratorModelId: orchestratorModelId ?? null,
    });
  },

  // --- ALPHA VISION: JARVIS MODE UNIFIED SESSION ---
  async jarvisGetState(): Promise<import("./types").JarvisSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke("jarvis_get_state");
  },

  async jarvisSetVisionModel(
    providerId: string | null,
    modelId: string | null
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_set_vision_model", { providerId, modelId });
  },

  async jarvisSetReasoningModel(
    providerId: string | null,
    modelId: string | null
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_set_reasoning_model", { providerId, modelId });
  },

  async jarvisSetModality(
    modality: import("./types").ResponseModality
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_set_modality", { modality });
  },

  async jarvisSetSessionMode(
    mode: import("./types").JarvisSessionMode
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_set_session_mode", { mode });
  },

  async jarvisNewConversation(): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_new_conversation");
  },

  async jarvisSetConversation(
    conversationId: string
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_set_conversation", { conversationId });
  },

  async jarvisSetPartialSubtitle(
    text: string,
    isFinal: boolean
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_set_partial_subtitle", { text, isFinal });
  },

  async jarvisInterrupt(reason?: string): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_interrupt", { reason: reason ?? null });
  },

  async jarvisRespondApproval(
    approvalId: string,
    approved: boolean
  ): Promise<import("./types").JarvisSnapshot> {
    requireTauri();
    return invoke("jarvis_respond_approval", { approvalId, approved });
  },

  async jarvisSubmitInput(input: {
    text: string;
    input_modality: "voice" | "text";
    conversation_id?: string | null;
    project_id?: string | null;
    provider_id?: string | null;
    model_id?: string | null;
    attachments?: string[];
  }): Promise<import("./types").JarvisInputReply> {
    requireTauri();
    return invoke("jarvis_submit_input", { input });
  },

  // --- OFFICIAL OPENCODE ACP EXTERNAL AGENT ---
  async opencodeGetStatus(
    refreshCli = true
  ): Promise<import("./types").OpenCodeStatusSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke("opencode_get_status", { refreshCli });
  },

  async opencodeSetEnabled(
    enabled: boolean
  ): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_set_enabled", { enabled });
  },

  async opencodeConnect(
    cwd?: string | null
  ): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_connect", { cwd: cwd ?? null });
  },

  async opencodeDisconnect(): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_disconnect");
  },

  async opencodeAuthenticate(
    methodId: string
  ): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_authenticate", { methodId });
  },

  async opencodeLaunchAuthLogin(): Promise<string> {
    requireTauri();
    return invoke("opencode_launch_auth_login");
  },

  async opencodeNewSession(
    cwd?: string | null,
    alphaConversationId?: string | null
  ): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_new_session", {
      cwd: cwd ?? null,
      alphaConversationId: alphaConversationId ?? null,
    });
  },

  async opencodeSelectModel(
    modelId: string
  ): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_select_model", { modelId });
  },

  async opencodeCancelTask(): Promise<import("./types").OpenCodeStatusSnapshot> {
    requireTauri();
    return invoke("opencode_cancel_task");
  },

  async opencodeRespondPermission(
    requestId: string,
    optionId: string | null
  ): Promise<boolean> {
    requireTauri();
    return invoke("opencode_respond_permission", { requestId, optionId });
  },

  // --- UNIFIED LOCAL-FIRST VOICE ENGINE ---
  async voiceGetStatus(): Promise<import("./types").VoiceStatus | null> {
    if (!isTauriRuntime()) return null;
    return invoke("voice_get_status");
  },

  async voiceGetSettings(): Promise<import("./types").VoiceSettings | null> {
    if (!isTauriRuntime()) return null;
    return invoke("voice_get_settings");
  },

  async voiceSaveSettings(
    settings: import("./types").VoiceSettings
  ): Promise<import("./types").VoiceSettings> {
    requireTauri();
    return invoke("voice_save_settings", { settings });
  },

  async voiceListDevices(): Promise<import("./types").VoiceDeviceInfo[]> {
    if (!isTauriRuntime()) return [];
    return invoke("voice_list_devices");
  },

  async voiceListVoices(): Promise<import("./types").VoiceTtsVoice[]> {
    if (!isTauriRuntime()) return [];
    return invoke("voice_list_voices");
  },

  async voiceStartRecording(): Promise<import("./types").VoiceStatus> {
    requireTauri();
    return invoke("voice_start_recording");
  },

  async voiceStopRecording(): Promise<import("./types").VoiceStopResult> {
    requireTauri();
    return invoke("voice_stop_recording");
  },

  async voiceCancelRecording(): Promise<import("./types").VoiceStatus> {
    requireTauri();
    return invoke("voice_cancel_recording");
  },

  async voiceProcessTranscript(
    transcript: string,
    visionMode?: string,
    speakReply = false
  ): Promise<import("./types").VoiceCommandOutcome> {
    requireTauri();
    return invoke("voice_process_transcript", {
      transcript,
      visionMode: visionMode ?? null,
      speakReply,
    });
  },

  async voiceSpeak(text: string): Promise<boolean> {
    requireTauri();
    return invoke("voice_speak", { text });
  },

  async voiceStopSpeaking(): Promise<import("./types").VoiceStatus> {
    requireTauri();
    return invoke("voice_stop_speaking");
  },

  async voiceInterruptAll(): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("voice_interrupt_all");
  },

  async voiceSetHandsFree(enabled: boolean): Promise<import("./types").VoiceSettings> {
    requireTauri();
    return invoke("voice_set_hands_free", { enabled });
  },

  async voiceSetWakeWord(
    enabled: boolean,
    phrase?: string
  ): Promise<import("./types").VoiceSettings> {
    requireTauri();
    return invoke("voice_set_wake_word", { enabled, phrase: phrase ?? null });
  },

  async listAgentProfiles(): Promise<AgentRoleProfile[]> {
    if (!isTauriRuntime()) return [];
    return invoke<AgentRoleProfile[]>("list_agent_profiles");
  },

  async saveAgentProfile(profile: AgentRoleProfile): Promise<AgentRoleProfile[]> {
    requireTauri();
    return invoke<AgentRoleProfile[]>("save_agent_profile", { profile });
  },

  async removeAgentProfile(profileId: string): Promise<AgentRoleProfile[]> {
    requireTauri();
    return invoke<AgentRoleProfile[]>("remove_agent_profile", { profileId });
  },

  async visionDelegateCommand(commandText: string, destructive = false): Promise<VisionStatus> {
    requireTauri();
    return invoke<VisionStatus>("vision_delegate_command", { commandText, destructive });
  },

  async getVisionStatus(): Promise<VisionStatus> {
    if (!isTauriRuntime()) {
      return {
        reachable: false,
        sidecar_managed: false,
        bind_addr: "127.0.0.1:8791",
        state: "OFFLINE",
        os: "browser",
        display_server: "unavailable",
        screen_capture_supported: false,
        mouse_control_supported: false,
        keyboard_control_supported: false,
        unsupported_reasons: ["Desktop shell not connected."],
        provider: "ollama",
        model: "not connected",
        local_only: true,
        mic_streaming: false,
        voice_mode: "text_only",
        hud_exclusion_active: false,
        active_agent: null,
        active_action: null,
        active_window: null,
        connected_display: null,
        preview_data_url: null,
        pending_approval: null,
        windows: [],
        audit_log: [],
        error: "Launch inside the Tauri desktop app or start `alpha vision ui` locally.",
      };
    }
    return invoke<VisionStatus>("get_vision_status");
  },

  async visionAction(
    action: "start" | "observe" | "pause" | "resume" | "stop" | "reset",
    payload?: Record<string, unknown>
  ): Promise<VisionStatus> {
    requireTauri();
    return invoke<VisionStatus>("vision_action", {
      action,
      payload: payload ?? null,
    });
  },

  async visionConfirm(ticketId: number, approve: boolean): Promise<VisionStatus> {
    requireTauri();
    return invoke<VisionStatus>("vision_confirm", { ticketId, approve });
  },

  async visionSetMic(active: boolean): Promise<VisionStatus> {
    requireTauri();
    return invoke<VisionStatus>("vision_set_mic", { active });
  },

  async listActivity(limit = 200): Promise<ActivityEvent[]> {
    if (!isTauriRuntime()) return [];
    return invoke<ActivityEvent[]>("list_activity", { limit });
  },

  async clearActivity(): Promise<void> {
    requireTauri();
    return invoke<void>("clear_activity");
  },

  async openProjectFolder(projectId: string): Promise<void> {
    requireTauri();
    return invoke<void>("open_project_folder", { projectId });
  },

  async getSettings(): Promise<AppSettings> {
    if (!isTauriRuntime()) {
      return {
        theme: "dark",
        default_provider: "ollama",
        default_model: "",
        telemetry_enabled: false,
        swarm_max_concurrent_agents: 8,
        swarm_max_delegation_depth: 2,
        swarm_default_token_budget: 200000,
        vision_local_only: true,
        vision_bind_addr: "127.0.0.1:8791",
        vision_require_approval: true,
        vision_mic_allowed: false,
        auto_open_last_project: true,
        reduce_motion_override: false,
        advanced_mode: false,
        providers: [],
        mcp_servers: [],
        config_path: "~/.alpha/config.toml",
        mcp_config_path: "~/.alpha/mcp.json",
      };
    }
    return invoke<AppSettings>("get_settings");
  },

  async saveSettings(input: SaveSettingsInput): Promise<AppSettings> {
    requireTauri();
    return invoke<AppSettings>("save_settings", { input });
  },

  async saveProviderKey(providerId: string, apiKey: string): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("save_provider_key", {
      providerId,
      apiKey,
    });
  },

  async removeProviderKey(providerId: string): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("remove_provider_key", {
      providerId,
    });
  },

  async captureScreenshotAttachment(): Promise<{
    path: string;
    name: string;
    size: number;
    preview_url: string;
    is_image: boolean;
  }> {
    requireTauri();
    return invoke("capture_screenshot_attachment");
  },

  async addMcpServer(name: string, transport: string, target: string): Promise<AppSettings> {
    requireTauri();
    return invoke<AppSettings>("add_mcp_server", { name, transport, target });
  },

  async removeMcpServer(name: string): Promise<AppSettings> {
    requireTauri();
    return invoke<AppSettings>("remove_mcp_server", { name });
  },

  async launchTerminalInProject(projectId: string): Promise<void> {
    requireTauri();
    return invoke<void>("launch_terminal_in_project", { projectId });
  },

  async startDaemon(): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("start_daemon");
  },

  // --- ALPHA VISION 2.0 ---
  async visionGetPerception(): Promise<import("./types").VisionObservation> {
    requireTauri();
    return invoke("vision_get_perception");
  },
  async visionGetFrames(): Promise<{ frames: import("./types").VisionFrameHistoryEntry[] }> {
    requireTauri();
    return invoke("vision_get_frames");
  },
  async visionSetPolicy(permissionProfile?: string, localOnly?: boolean): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("vision_set_policy", {
      permissionProfile: permissionProfile ?? null,
      localOnly: localOnly ?? null,
    });
  },
  async visionObserveTarget(target: string, targetId?: string): Promise<VisionStatus> {
    requireTauri();
    return invoke("vision_observe_target", { target, targetId: targetId ?? null });
  },
  async visionRunVerifiedTask(request: Record<string, unknown>): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("vision_run_verified_task", { request });
  },

  // --- ALPHA MEMORY ---
  async memoryGetStats(): Promise<import("./types").MemoryStorageStats | null> {
    if (!isTauriRuntime()) return null;
    return invoke("memory_get_stats");
  },
  async memoryListProjects(): Promise<import("./types").MemoryProjectIndex[]> {
    if (!isTauriRuntime()) return [];
    return invoke("memory_list_projects");
  },
  async memoryListCollections(projectId?: string): Promise<import("./types").MemoryCollection[]> {
    if (!isTauriRuntime()) return [];
    return invoke("memory_list_collections", { projectId: projectId ?? null });
  },
  async memoryListItems(projectId?: string, category?: string, limit = 100): Promise<import("./types").MemoryItem[]> {
    if (!isTauriRuntime()) return [];
    return invoke("memory_list_items", {
      projectId: projectId ?? null,
      category: category ?? null,
      requestingAgentId: null,
      limit,
    });
  },
  async memoryDeleteItem(memoryId: string): Promise<boolean> {
    requireTauri();
    return invoke("memory_delete_item", { memoryId, requestingAgentId: null });
  },
  async memoryDeleteProject(projectId: string): Promise<boolean> {
    requireTauri();
    return invoke("memory_delete_project", { projectId });
  },
  async memorySearch(
    query: Record<string, unknown>,
    embeddingProvider?: string,
    embeddingModel?: string,
    embeddingEndpoint?: string
  ): Promise<import("./types").MemorySearchResponse> {
    requireTauri();
    return invoke("memory_search", {
      query,
      embeddingProvider: embeddingProvider ?? null,
      embeddingModel: embeddingModel ?? null,
      embeddingEndpoint: embeddingEndpoint ?? null,
    });
  },
  async memoryIngestProject(
    path: string,
    projectName?: string,
    forceReindex = false,
    embeddingProvider?: string,
    embeddingModel?: string,
    embeddingEndpoint?: string
  ): Promise<import("./types").MemoryIngestReport> {
    requireTauri();
    return invoke("memory_ingest_project", {
      path,
      projectName: projectName ?? null,
      forceReindex,
      embeddingProvider: embeddingProvider ?? null,
      embeddingModel: embeddingModel ?? null,
      embeddingEndpoint: embeddingEndpoint ?? null,
    });
  },
  async memoryCancelIngest(): Promise<boolean> {
    requireTauri();
    return invoke("memory_cancel_ingest");
  },
  async memoryQueryGraph(projectId: string, search?: string): Promise<import("./types").MemoryGraphSnapshot> {
    requireTauri();
    return invoke("memory_query_graph", {
      options: { project_id: projectId, search: search ?? null, limit: 150 },
    });
  },
  async memoryListExclusions(projectId?: string): Promise<import("./types").MemoryExclusionRule[]> {
    if (!isTauriRuntime()) return [];
    return invoke("memory_list_exclusions", { projectId: projectId ?? null });
  },
  async memoryAddExclusion(pattern: string, reason: string, projectId?: string): Promise<import("./types").MemoryExclusionRule> {
    requireTauri();
    return invoke("memory_add_exclusion", { projectId: projectId ?? null, pattern, reason });
  },
  async memoryRemoveExclusion(ruleId: string): Promise<boolean> {
    requireTauri();
    return invoke("memory_remove_exclusion", { ruleId });
  },
  async memoryGetPrivacy(): Promise<import("./types").MemoryPrivacySettings | null> {
    if (!isTauriRuntime()) return null;
    return invoke("memory_get_privacy");
  },
  async memoryUpdatePrivacy(settings: import("./types").MemoryPrivacySettings): Promise<import("./types").MemoryPrivacySettings> {
    requireTauri();
    return invoke("memory_update_privacy", { settings });
  },
  async memoryCreateBackup(destPath: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("memory_create_backup", { destPath });
  },
  async memoryRestoreBackup(backupPath: string): Promise<import("./types").MemoryStorageStats> {
    requireTauri();
    return invoke("memory_restore_backup", { backupPath });
  },

  // --- PROJECT -> PRODUCT ---
  async productListWorkspaces(): Promise<import("./types").ProductWorkspaceState[]> {
    if (!isTauriRuntime()) return [];
    return invoke("product_list_workspaces");
  },
  async productAnalyzeRepository(
    path: string,
    intakeMode?: import("./types").IntakeMode,
    ideaSummary?: string
  ): Promise<{ project_id: string; product_state: import("./types").ProductWorkspaceState }> {
    requireTauri();
    return invoke("product_analyze_repository", {
      path,
      intakeMode: intakeMode ?? "existing_repository",
      ideaSummary: ideaSummary ?? null,
    });
  },
  async productApproveRoadmapItem(
    projectId: string,
    itemId: string,
    approved: boolean,
    priority?: number
  ): Promise<import("./types").ProductWorkspaceState> {
    requireTauri();
    return invoke("product_approve_roadmap_item", {
      projectId,
      itemId,
      approved,
      priority: priority ?? null,
    });
  },
  async productUpdateQualityGate(
    projectId: string,
    itemId: string,
    gate: import("./types").QualityGateKind,
    gateState: import("./types").QualityGateState,
    evidence?: string
  ): Promise<import("./types").ProductWorkspaceState> {
    requireTauri();
    return invoke("product_update_quality_gate", {
      projectId,
      itemId,
      gate,
      gateState,
      evidence: evidence ?? null,
    });
  },
  async productGenerateDoc(
    projectId: string,
    kind: string
  ): Promise<[import("./types").ProductWorkspaceState, string]> {
    requireTauri();
    return invoke("product_generate_doc", { projectId, kind });
  },
  async productExportPlan(projectId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("product_export_plan", { projectId });
  },
  async productValidateRoadmap(projectId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("product_validate_roadmap", { projectId });
  },

  // --- INDEPENDENT PROVIDER MODEL SELECTION & DIAGNOSTICS ---
  async setProviderModel(
    providerId: string,
    modelId: string
  ): Promise<AppSettings> {
    requireTauri();
    return invoke<AppSettings>("set_provider_model", { providerId, modelId });
  },
  async addManualProviderModel(
    providerId: string,
    modelId: string
  ): Promise<import("./types").ProviderRegistryEntry[]> {
    requireTauri();
    return invoke("add_manual_provider_model", { providerId, modelId });
  },
  async diagnoseProvider(
    providerId: string,
    modelId?: string | null
  ): Promise<import("./types").ProviderDiagnosticReport> {
    requireTauri();
    return invoke("diagnose_provider", { providerId, modelId: modelId ?? null });
  },
  async testProviderGeneration(
    providerId: string,
    modelId?: string | null
  ): Promise<import("./types").ProviderGenerationTestResult> {
    requireTauri();
    return invoke("test_provider_generation", { providerId, modelId: modelId ?? null });
  },

  // --- INDEPENDENT SQLITE CONVERSATIONS ---
  async createConversation(input?: {
    title?: string | null;
    project_id?: string | null;
    provider_id?: string | null;
    model_id?: string | null;
  }): Promise<import("./types").ConversationRecord> {
    requireTauri();
    return invoke("create_conversation", {
      title: input?.title ?? null,
      projectId: input?.project_id ?? null,
      providerId: input?.provider_id ?? null,
      modelId: input?.model_id ?? null,
    });
  },
  async listConversations(
    includeArchived = false,
    limit = 100
  ): Promise<import("./types").ConversationRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke("list_conversations", { includeArchived, limit });
  },
  async getConversation(
    conversationId: string
  ): Promise<import("./types").ConversationRecord | null> {
    if (!isTauriRuntime()) return null;
    return invoke("get_conversation", { conversationId });
  },
  async renameConversation(
    conversationId: string,
    title: string
  ): Promise<import("./types").ConversationRecord> {
    requireTauri();
    return invoke("rename_conversation", { conversationId, title });
  },
  async archiveConversation(
    conversationId: string,
    archived: boolean
  ): Promise<import("./types").ConversationRecord> {
    requireTauri();
    return invoke("archive_conversation", { conversationId, archived });
  },
  async deleteConversation(conversationId: string): Promise<boolean> {
    requireTauri();
    return invoke("delete_conversation", { conversationId });
  },
  async setActiveConversation(conversationId: string | null): Promise<string | null> {
    if (!isTauriRuntime()) return conversationId;
    return invoke("set_active_conversation", { conversationId });
  },
  async addConversationMessage(input: {
    conversation_id: string;
    role: string;
    content: string;
    execution_id?: string | null;
    provider_id?: string | null;
    model_id?: string | null;
    status?: string | null;
    error_message?: string | null;
  }): Promise<import("./types").ConversationMessageRecord> {
    requireTauri();
    return invoke("add_conversation_message", {
      conversationId: input.conversation_id,
      role: input.role,
      content: input.content,
      executionId: input.execution_id ?? null,
      providerId: input.provider_id ?? null,
      modelId: input.model_id ?? null,
      status: input.status ?? null,
      errorMessage: input.error_message ?? null,
    });
  },
  async updateConversationMessage(
    messageId: string,
    content: string,
    status: string,
    errorMessage?: string | null
  ): Promise<boolean> {
    requireTauri();
    return invoke("update_conversation_message", {
      messageId,
      content,
      status,
      errorMessage: errorMessage ?? null,
    });
  },
  async getConversationMessages(
    conversationId: string
  ): Promise<import("./types").ConversationMessageRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke("get_conversation_messages", { conversationId });
  },
  async searchConversations(
    query: string,
    limit = 50
  ): Promise<import("./types").ConversationRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke("search_conversations", { query, limit });
  },
};
