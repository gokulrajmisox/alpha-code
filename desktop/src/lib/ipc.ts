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

  // --- LOCAL OLLAMA DUAL-MODEL RUNTIME & AUTONOMOUS COMPUTER-USE ---
  async ollamaGetStatus(): Promise<import("./types").OllamaRuntimeStatus | null> {
    if (!isTauriRuntime()) return null;
    return invoke("ollama_get_status");
  },

  async ollamaSaveConfig(
    config: import("./types").OllamaConfig
  ): Promise<import("./types").OllamaRuntimeStatus> {
    requireTauri();
    return invoke("ollama_save_config", { config });
  },

  async ollamaLoadModel(model: string): Promise<import("./types").OllamaRuntimeStatus> {
    requireTauri();
    return invoke("ollama_load_model", { model });
  },

  async ollamaUnloadModel(model: string): Promise<import("./types").OllamaRuntimeStatus> {
    requireTauri();
    return invoke("ollama_unload_model", { model });
  },

  async ollamaUnloadAll(): Promise<number> {
    requireTauri();
    return invoke("ollama_unload_all");
  },

  async ollamaVisionAnalyze(
    prompt: string,
    monitorId?: string | null,
    modelOverride?: string | null
  ): Promise<import("./types").OllamaChatResponse> {
    requireTauri();
    return invoke("ollama_vision_analyze", {
      prompt,
      monitorId: monitorId ?? null,
      modelOverride: modelOverride ?? null,
    });
  },

  async ollamaChatLocal(
    messages: import("./types").OllamaChatMessage[],
    modelOverride?: string | null,
    temperature?: number
  ): Promise<import("./types").OllamaChatResponse> {
    requireTauri();
    return invoke("ollama_chat_local", {
      messages,
      modelOverride: modelOverride ?? null,
      temperature: temperature ?? null,
    });
  },

  async visionGetUnifiedObservation(
    monitorId?: string | null,
    includeScreenshot = true
  ): Promise<import("./types").UnifiedObservation> {
    requireTauri();
    return invoke("vision_get_unified_observation", {
      monitorId: monitorId ?? null,
      includeScreenshot,
    });
  },

  async visionDiscoverApps(): Promise<import("./types").DiscoveredApp[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision_discover_apps");
  },

  async visionStartAutonomousTask(input: {
    goal: string;
    conversationId?: string | null;
    dryRun?: boolean;
  }): Promise<import("./types").ComputerUseTaskRecord> {
    requireTauri();
    return invoke("vision_start_autonomous_task", {
      goal: input.goal,
      conversationId: input.conversationId ?? null,
      dryRun: input.dryRun ?? false,
      limits: null,
    });
  },

  async visionPauseTask(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision_pause_task");
  },

  async visionResumeTask(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision_resume_task");
  },

  async visionCancelTask(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision_cancel_task");
  },

  async visionApproveStep(approvalId: string, approved: boolean): Promise<void> {
    requireTauri();
    return invoke("vision_approve_step", { approvalId, approved });
  },

  async visionGetTaskHistory(): Promise<import("./types").ComputerUseTaskRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision_get_task_history");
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

  async startMic(): Promise<import("./types").VoiceStatus> {
    requireTauri();
    return invoke("start_mic");
  },

  async stopMic(): Promise<import("./types").VoiceStatus> {
    if (!isTauriRuntime()) {
      return {
        enabled: false,
        state: "idle",
        recording: false,
        speaking: false,
        hands_free_active: false,
        wake_word_active: false,
        cloud_stt_active: false,
        local_whisper_available: false,
        local_piper_available: false,
        windows_sapi_available: false,
        native_mic_available: false,
        last_transcript: null,
        last_spoken: null,
        last_error: null,
        settings: {} as import("./types").VoiceSettings,
      };
    }
    return invoke("stop_mic");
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

  // === Shared Daemon Session & Full TUI Parity ===
  async daemonEnsureRunning(): Promise<DaemonConnectionStatus> {
    requireTauri();
    return invoke<DaemonConnectionStatus>("daemon_ensure_running");
  },
  async daemonListSessions(
    includeArchived = false,
    limit = 100
  ): Promise<import("./types").SharedSessionSummary[]> {
    if (!isTauriRuntime()) return [];
    return invoke("daemon_list_sessions", { includeArchived, limit });
  },
  async daemonAttachSession(opts?: {
    workingDir?: string | null;
    targetSessionId?: string | null;
    allowTakeover?: boolean;
    autoStart?: boolean;
  }): Promise<import("./types").AttachSessionResult> {
    requireTauri();
    return invoke("daemon_attach_session", {
      workingDir: opts?.workingDir ?? null,
      targetSessionId: opts?.targetSessionId ?? null,
      allowTakeover: opts?.allowTakeover ?? true,
      autoStart: opts?.autoStart ?? true,
    });
  },
  async daemonDetachSession(sessionId: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("daemon_detach_session", { sessionId });
  },
  async daemonGetSessionSnapshot(
    sessionId: string
  ): Promise<import("./types").DaemonSessionSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke("daemon_get_session_snapshot", { sessionId });
  },
  async daemonSendMessage(input: {
    sessionId: string;
    content: string;
    images?: [string, string][];
    activeSkill?: string | null;
    noReply?: boolean;
    systemReminder?: string | null;
  }): Promise<unknown> {
    requireTauri();
    return invoke("daemon_send_message", {
      sessionId: input.sessionId,
      content: input.content,
      images: input.images ?? [],
      activeSkill: input.activeSkill ?? null,
      noReply: input.noReply ?? false,
      systemReminder: input.systemReminder ?? null,
    });
  },
  async daemonSoftInterrupt(input: {
    sessionId: string;
    content: string;
    images?: [string, string][];
    urgent?: boolean;
    clientId?: string | null;
  }): Promise<unknown> {
    requireTauri();
    return invoke("daemon_soft_interrupt", {
      sessionId: input.sessionId,
      content: input.content,
      images: input.images ?? [],
      urgent: input.urgent ?? false,
      clientId: input.clientId ?? null,
    });
  },
  async daemonCancelSoftInterrupts(
    sessionId: string,
    clientIds?: string[] | null
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_cancel_soft_interrupts", {
      sessionId,
      clientIds: clientIds ?? null,
    });
  },
  async daemonCancelSession(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_cancel_session", { sessionId });
  },
  async daemonBackgroundTool(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_background_tool", { sessionId });
  },
  async daemonStdinResponse(
    sessionId: string,
    requestId: string,
    input: string
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_stdin_response", { sessionId, requestId, input });
  },
  async daemonInputShell(sessionId: string, command: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_input_shell", { sessionId, command });
  },
  async daemonGetHistory(sessionId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_get_history", { sessionId });
  },
  async daemonClearSession(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_clear_session", { sessionId });
  },
  async daemonRewind(sessionId: string, messageIndex: number): Promise<unknown> {
    requireTauri();
    return invoke("daemon_rewind", { sessionId, messageIndex });
  },
  async daemonRewindUndo(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_rewind_undo", { sessionId });
  },
  async daemonRenameSession(sessionId: string, title: string | null): Promise<unknown> {
    requireTauri();
    return invoke("daemon_rename_session", { sessionId, title });
  },
  async daemonSetSessionSaved(
    sessionId: string,
    saved: boolean,
    label?: string | null
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_session_saved", { sessionId, saved, label: label ?? null });
  },
  async daemonSplitSession(sessionId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_split_session", { sessionId });
  },
  async daemonTransferSession(sessionId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_transfer_session", { sessionId });
  },
  async daemonCompact(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_compact", { sessionId });
  },
  async daemonGetTodos(sessionId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_get_todos", { sessionId });
  },
  async daemonResumeAllSessions(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_resume_all_sessions", { sessionId });
  },
  async daemonGetModelCatalog(
    sessionId: string,
    subscribeUsageUpdates = true
  ): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_get_model_catalog", { sessionId, subscribeUsageUpdates });
  },
  async daemonRefreshModels(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_refresh_models", { sessionId });
  },
  async daemonSetModel(sessionId: string, model: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_model", { sessionId, model });
  },
  async daemonCycleModel(sessionId: string, direction: number): Promise<unknown> {
    requireTauri();
    return invoke("daemon_cycle_model", { sessionId, direction });
  },
  async daemonSetReasoningEffort(sessionId: string, effort: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_reasoning_effort", { sessionId, effort });
  },
  async daemonSetServiceTier(sessionId: string, serviceTier: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_service_tier", { sessionId, serviceTier });
  },
  async daemonSetTransport(sessionId: string, transport: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_transport", { sessionId, transport });
  },
  async daemonSetContextCap(
    sessionId: string,
    maxContextTokens: number | null
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_context_cap", { sessionId, maxContextTokens });
  },
  async daemonSetCompactionMode(sessionId: string, mode: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_compaction_mode", { sessionId, mode });
  },
  async daemonAccountUsage(sessionId: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_account_usage", { sessionId });
  },
  async daemonSwitchAccount(
    sessionId: string,
    provider: string,
    label: string
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_switch_account", { sessionId, provider, label });
  },
  async daemonNotifyAuthChanged(provider?: string | null): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("daemon_notify_auth_changed", { provider: provider ?? null });
  },
  async daemonListTools(sessionId: string): Promise<Record<string, unknown>[]> {
    requireTauri();
    return invoke("daemon_list_tools", { sessionId });
  },
  async daemonConfigureTools(input: {
    sessionId: string;
    enabled?: string[] | null;
    disabled: string[];
    systemPromptAppend?: string | null;
  }): Promise<unknown> {
    requireTauri();
    return invoke("daemon_configure_tools", {
      sessionId: input.sessionId,
      enabled: input.enabled ?? null,
      disabled: input.disabled,
      systemPromptAppend: input.systemPromptAppend ?? null,
    });
  },
  async daemonSetFeature(
    sessionId: string,
    feature: "Memory" | "Swarm" | "Autoreview" | "Autojudge",
    enabled: boolean
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_feature", { sessionId, feature, enabled });
  },
  async daemonSetAgentModel(
    sessionId: string,
    target: string,
    model: string | null,
    global = false
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_agent_model", { sessionId, target, model, global });
  },
  async daemonSetSubagentModel(sessionId: string, model: string | null): Promise<unknown> {
    requireTauri();
    return invoke("daemon_set_subagent_model", { sessionId, model });
  },
  async daemonRunSubagent(input: {
    sessionId: string;
    prompt: string;
    subagentType?: string;
    model?: string | null;
  }): Promise<unknown> {
    requireTauri();
    return invoke("daemon_run_subagent", {
      sessionId: input.sessionId,
      prompt: input.prompt,
      subagentType: input.subagentType ?? "general",
      model: input.model ?? null,
    });
  },
  async daemonRuntimeCommand(
    sessionId: string,
    command: string,
    args: string[] = []
  ): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_runtime_command", { sessionId, command, args });
  },
  async daemonTriggerMemoryExtraction(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_trigger_memory_extraction", { sessionId });
  },
  async daemonCommSpawn(input: {
    sessionId: string;
    initialMessage?: string;
    workingDir?: string;
    model?: string;
    effort?: string;
    label?: string;
  }): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_comm_spawn", {
      sessionId: input.sessionId,
      initialMessage: input.initialMessage ?? null,
      workingDir: input.workingDir ?? null,
      model: input.model ?? null,
      effort: input.effort ?? null,
      label: input.label ?? null,
    });
  },
  async daemonCommAssignRole(
    sessionId: string,
    targetSession: string,
    role: string
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_comm_assign_role", { sessionId, targetSession, role });
  },
  async daemonCommPlanDecision(
    sessionId: string,
    proposerSession: string,
    approved: boolean,
    reason?: string
  ): Promise<unknown> {
    requireTauri();
    return invoke("daemon_comm_plan_decision", {
      sessionId,
      proposerSession,
      approved,
      reason: reason ?? null,
    });
  },
  async daemonReloadServer(sessionId: string): Promise<unknown> {
    requireTauri();
    return invoke("daemon_reload_server", { sessionId });
  },
  async getAlphaConfig(): Promise<import("./types").AlphaConfigSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke("get_alpha_config");
  },
  async saveAlphaConfigPatch(
    patches: import("./types").ConfigPatchEntry[]
  ): Promise<import("./types").AlphaConfigSnapshot> {
    requireTauri();
    return invoke("save_alpha_config_patch", { patches });
  },
  async exportFullConfig(): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("export_full_config");
  },
  async importFullConfig(bundle: Record<string, unknown>): Promise<string[]> {
    requireTauri();
    return invoke("import_full_config", { bundle });
  },
  async listSkills(projectId?: string | null): Promise<import("./types").DiscoveredSkill[]> {
    if (!isTauriRuntime()) return [];
    return invoke("list_skills", { projectId: projectId ?? null });
  },
  async saveSkill(input: {
    projectId?: string | null;
    scope: "workspace" | "global";
    name: string;
    content: string;
  }): Promise<import("./types").DiscoveredSkill> {
    requireTauri();
    return invoke("save_skill", {
      projectId: input.projectId ?? null,
      scope: input.scope,
      name: input.name,
      content: input.content,
    });
  },
  async readSkillFile(path: string): Promise<string> {
    requireTauri();
    return invoke("read_skill_file", { path });
  },
  async listSlashCommands(
    projectId?: string | null
  ): Promise<import("./types").SlashCommandDef[]> {
    if (!isTauriRuntime()) return [];
    return invoke("list_slash_commands", { projectId: projectId ?? null });
  },
  async runSlashCommand(input: {
    sessionId?: string | null;
    projectId?: string | null;
    rawInput: string;
  }): Promise<import("./types").SlashCommandOutcome> {
    requireTauri();
    return invoke("run_slash_command", {
      sessionId: input.sessionId ?? null,
      projectId: input.projectId ?? null,
      rawInput: input.rawInput,
    });
  },
  async writeWorkspaceFile(
    projectId: string,
    relativePath: string,
    content: string
  ): Promise<number> {
    requireTauri();
    return invoke("write_workspace_file", { projectId, relativePath, content });
  },
  async deleteWorkspaceFile(projectId: string, relativePath: string): Promise<void> {
    requireTauri();
    return invoke("delete_workspace_file", { projectId, relativePath });
  },
  async createWorkspaceDir(projectId: string, relativePath: string): Promise<void> {
    requireTauri();
    return invoke("create_workspace_dir", { projectId, relativePath });
  },
  async getWorkspaceGitDiff(
    projectId: string,
    relativePath?: string | null,
    staged = false
  ): Promise<import("./types").GitDiffSnapshot> {
    requireTauri();
    return invoke("get_workspace_git_diff", {
      projectId,
      relativePath: relativePath ?? null,
      staged,
    });
  },
  async gitStageFiles(
    projectId: string,
    paths: string[],
    unstage = false
  ): Promise<void> {
    requireTauri();
    return invoke("git_stage_files", { projectId, paths, unstage });
  },
  async gitCommitChanges(projectId: string, message: string): Promise<string> {
    requireTauri();
    return invoke("git_commit_changes", { projectId, message });
  },
  async gitListProjectBranches(
    projectId: string
  ): Promise<import("./types").GitBranchList> {
    requireTauri();
    return invoke("git_list_project_branches", { projectId });
  },
  async gitCheckoutProjectBranch(
    projectId: string,
    branch: string,
    create = false
  ): Promise<string> {
    requireTauri();
    return invoke("git_checkout_project_branch", { projectId, branch, create });
  },
  async gitListProjectWorktrees(
    projectId: string
  ): Promise<import("./types").GitWorktreeEntry[]> {
    requireTauri();
    return invoke("git_list_project_worktrees", { projectId });
  },
  async searchWorkspaceFiles(
    projectId: string,
    query: string,
    maxResults = 80
  ): Promise<import("./types").WorkspaceSearchHit[]> {
    requireTauri();
    return invoke("search_workspace_files", { projectId, query, maxResults });
  },
  async daemonSetRoute(input: {
    sessionId: string;
    model: string;
    providerLabel: string;
    apiMethod: string;
    detail?: string | null;
  }): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("daemon_set_route", {
      sessionId: input.sessionId,
      model: input.model,
      providerLabel: input.providerLabel,
      apiMethod: input.apiMethod,
      detail: input.detail ?? null,
    });
  },
  async getCliIntegrationsStatus(
    sessionId?: string | null
  ): Promise<import("./types").CliIntegrationsSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke("get_cli_integrations_status", { sessionId: sessionId ?? null });
  },
  async launchProviderLogin(provider: string): Promise<string> {
    requireTauri();
    return invoke("launch_provider_login", { provider });
  },
  // --- Granular Agent Access Control ---
  async permissionsGetState(
    sessionId?: string | null,
    workspaceId?: string | null
  ): Promise<import("./types").PermissionStateSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke("permissions_get_state", {
      sessionId: sessionId ?? null,
      workspaceId: workspaceId ?? null,
    });
  },
  async permissionsSetPreset(input: {
    scope: import("./types").PermissionScope;
    scopeId?: string | null;
    preset: import("./types").PermissionPreset;
    confirmFullControl?: boolean;
  }): Promise<import("./types").PermissionPolicy> {
    requireTauri();
    return invoke("permissions_set_preset", {
      scope: input.scope,
      scopeId: input.scopeId ?? null,
      preset: input.preset,
      confirmFullControl: input.confirmFullControl ?? false,
    });
  },
  async permissionsSetCapability(input: {
    scope: import("./types").PermissionScope;
    scopeId?: string | null;
    capability: import("./types").PermissionCapability;
    rule: import("./types").CapabilityRule;
  }): Promise<import("./types").PermissionPolicy> {
    requireTauri();
    return invoke("permissions_set_capability", {
      scope: input.scope,
      scopeId: input.scopeId ?? null,
      capability: input.capability,
      rule: input.rule,
    });
  },
  async permissionsRevokeCapability(input: {
    scope: import("./types").PermissionScope;
    scopeId?: string | null;
    capability: import("./types").PermissionCapability;
  }): Promise<import("./types").PermissionPolicy> {
    requireTauri();
    return invoke("permissions_revoke_capability", {
      scope: input.scope,
      scopeId: input.scopeId ?? null,
      capability: input.capability,
    });
  },
  async permissionsRevokeAll(input: {
    scope: import("./types").PermissionScope;
    scopeId?: string | null;
  }): Promise<import("./types").PermissionPolicy> {
    requireTauri();
    return invoke("permissions_revoke_all", {
      scope: input.scope,
      scopeId: input.scopeId ?? null,
    });
  },
  async permissionsRespondApproval(input: {
    requestId: string;
    approved: boolean;
    rememberScope?: import("./types").PermissionScope | null;
  }): Promise<boolean> {
    requireTauri();
    return invoke("permissions_respond_approval", {
      requestId: input.requestId,
      approved: input.approved,
      rememberScope: input.rememberScope ?? null,
    });
  },
  async permissionsGetAuditLog(
    limit = 100
  ): Promise<import("./types").PermissionAuditEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke("permissions_get_audit_log", { limit });
  },
  async permissionsClearAuditLog(): Promise<void> {
    requireTauri();
    return invoke("permissions_clear_audit_log");
  },
  // --- Alpha Swarm (Orchestrator) ---
  async swarmGetAvailableAgents(): Promise<import("./types").ConnectedSwarmAgent[]> {
    if (!isTauriRuntime()) return [];
    return invoke("swarm_get_available_agents");
  },
  async swarmStartRun(input: {
    sessionId: string;
    workspaceId?: string | null;
    workingDir?: string | null;
    prompt: string;
    maxParallel?: number;
  }): Promise<import("./types").SwarmOrchestratorRun> {
    requireTauri();
    return invoke("swarm_start_run", {
      sessionId: input.sessionId,
      workspaceId: input.workspaceId ?? null,
      workingDir: input.workingDir ?? null,
      prompt: input.prompt,
      maxParallel: input.maxParallel ?? 2,
    });
  },
  async swarmGetActiveRuns(): Promise<import("./types").SwarmOrchestratorRun[]> {
    if (!isTauriRuntime()) return [];
    return invoke("swarm_get_active_runs");
  },
  async swarmCancelRun(runId: string): Promise<boolean> {
    requireTauri();
    return invoke("swarm_cancel_run", { runId });
  },
  // --- Git revert & Per-chat model persistence ---
  async gitRevertFile(projectId: string, relativePath: string): Promise<string> {
    requireTauri();
    return invoke("git_revert_file", { projectId, relativePath });
  },
  async getChatModels(): Promise<Record<string, import("./types").PerChatModelSelection>> {
    if (!isTauriRuntime()) return {};
    return invoke("get_chat_models");
  },
  async setChatModel(
    chatId: string,
    selection: import("./types").PerChatModelSelection
  ): Promise<import("./types").PerChatModelSelection> {
    requireTauri();
    return invoke("set_chat_model", { chatId, selection });
  },
  async removeChatModel(chatId: string): Promise<void> {
    requireTauri();
    return invoke("remove_chat_model", { chatId });
  },
  // --- System-wide desktop, filesystem, and terminal autonomy tools ---
  async desktopListTools(): Promise<Record<string, unknown>[]> {
    if (!isTauriRuntime()) return [];
    return invoke("desktop_list_tools");
  },
  async desktopListDrives(): Promise<{ name: string; path: string; is_dir: boolean; kind: string }[]> {
    if (!isTauriRuntime()) return [];
    return invoke("desktop_list_drives");
  },
  async desktopListDynamicApps(): Promise<{ name: string; path: string; source: string }[]> {
    if (!isTauriRuntime()) return [];
    return invoke("desktop_list_dynamic_apps");
  },
  async desktopToolCall(
    name: string,
    argumentsObj: Record<string, unknown>,
    cwd?: string | null
  ): Promise<{
    tool_name: string;
    output: string;
    stdout: string;
    stderr: string;
    is_error: boolean;
    duration_ms: number;
  }> {
    requireTauri();
    return invoke("desktop_tool_call", {
      name,
      arguments: argumentsObj,
      cwd: cwd ?? null,
    });
  },
  async terminalListSessions(): Promise<
    {
      session_id: string;
      shell: string;
      cwd: string;
      pid: number | null;
      running: boolean;
      exit_code: number | null;
      started_at: string;
      buffered_lines: number;
    }[]
  > {
    if (!isTauriRuntime()) return [];
    return invoke("terminal_list_sessions");
  },
  async terminalStopAll(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("terminal_stop_all");
  },
  // --- Floating Desktop Companion (Kip) ---
  async companionToggle(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("companion_toggle");
  },
  async companionShow(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("companion_show");
  },
  async companionHide(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("companion_hide");
  },
  async companionOpenVision(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("companion_open_vision");
  },
  async companionSetExpanded(expanded: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return expanded;
    return invoke("companion_set_expanded", { expanded });
  },
  async companionSetPosition(x: number, y: number): Promise<{ x: number; y: number }> {
    requireTauri();
    return invoke("companion_set_position", { x, y });
  },
  // --- Native GitHub integration (official `gh` CLI + OS keyring, zero exposed tokens) ---
  async githubStatus(): Promise<import("./types").GitHubAuthStatusEx | null> {
    if (!isTauriRuntime()) return null;
    return invoke("github_status");
  },
  async githubListRepos(
    query?: string | null,
    limit = 20
  ): Promise<
    {
      name_with_owner: string;
      name: string;
      description: string | null;
      default_branch: string | null;
      is_private: boolean;
      url: string;
      pushed_at: string | null;
    }[]
  > {
    if (!isTauriRuntime()) return [];
    return invoke("github_list_repos", { query: query ?? null, limit });
  },
  async githubListBranches(repo: string): Promise<Record<string, unknown>[]> {
    requireTauri();
    return invoke("github_list_branches", { repo });
  },
  async githubListCommits(repo: string, limit = 10): Promise<Record<string, unknown>[]> {
    requireTauri();
    return invoke("github_list_commits", { repo, limit });
  },
  async githubListIssues(repo: string, state = "open", limit = 15): Promise<Record<string, unknown>[]> {
    requireTauri();
    return invoke("github_list_issues", { repo, state, limit });
  },
  async githubListPrs(repo: string, state = "open", limit = 15): Promise<Record<string, unknown>[]> {
    requireTauri();
    return invoke("github_list_prs", { repo, state, limit });
  },
  async githubGetRepoTree(repo: string, path?: string | null): Promise<Record<string, unknown>[]> {
    requireTauri();
    return invoke("github_get_repo_tree", { repo, path: path ?? null });
  },
  async githubCloneRepo(repo: string, destDir: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_clone_repo", { repo, destDir });
  },
  async githubCreatePr(input: {
    repoDir: string;
    title: string;
    body: string;
    base?: string | null;
    confirmed: boolean;
  }): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_create_pr", {
      repoDir: input.repoDir,
      title: input.title,
      body: input.body,
      base: input.base ?? null,
      confirmed: input.confirmed,
    });
  },
  async githubPrepareContext(repo: string): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_prepare_context", { repo });
  },
  // --- Unified Chat File Access & Native Windows Explorer Integration ---
  async resolveWorkspaceAbsPath(projectId: string | null, path: string): Promise<string> {
    requireTauri();
    return invoke("resolve_workspace_abs_path", { projectId, path });
  },
  async openFileInOs(projectId: string | null, path: string): Promise<void> {
    requireTauri();
    return invoke("open_file_in_os", { projectId, path });
  },
  async revealFileInExplorer(projectId: string | null, path: string): Promise<void> {
    requireTauri();
    return invoke("reveal_file_in_explorer", { projectId, path });
  },
  async openParentInExplorer(projectId: string | null, path: string): Promise<void> {
    requireTauri();
    return invoke("open_parent_in_explorer", { projectId, path });
  },
  // --- Alpha Vision 2.0 Autonomous Desktop Intelligence Orchestrator ---
  async vision2GetContext(): Promise<{
    session_id: string;
    task_id: string | null;
    state: string | null;
    current_objective: string | null;
    active_app: string | null;
    active_window: Record<string, unknown> | null;
    open_windows_count: number;
    monitors: Record<string, unknown>[];
    previous_observation: Record<string, unknown> | null;
    current_observation: Record<string, unknown> | null;
    pending_action: string | null;
    last_verified_result: string | null;
    recovery_attempts: number;
  } | null> {
    if (!isTauriRuntime()) return null;
    return invoke("vision2_get_context");
  },
  async vision2GetRingHistory(): Promise<
    {
      frame_id: number;
      fingerprint: string;
      captured_at_ms: number;
      active_window_title: string | null;
      active_window_id: number | null;
      open_window_count: number;
      monitor_count: number;
      element_count: number;
      width: number;
      height: number;
      changed: boolean;
    }[]
  > {
    if (!isTauriRuntime()) return [];
    return invoke("vision2_get_ring_history");
  },
  async vision2StartPerception(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision2_start_perception");
  },
  async vision2StopPerception(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("vision2_stop_perception");
  },
  async vision2ExecuteVerified(input: {
    toolName: string;
    arguments: Record<string, unknown>;
    cwd?: string | null;
  }): Promise<{
    tool: string;
    is_error: boolean;
    output: string;
    verification: {
      outcome: "verified_changed" | "unchanged" | "failed";
      reason: string;
      window_changed: boolean;
      frame_changed: boolean;
      should_retry: boolean;
    };
    risk: "low" | "normal" | "high_impact";
  }> {
    requireTauri();
    return invoke("vision2_execute_verified", {
      toolName: input.toolName,
      arguments: input.arguments,
      cwd: input.cwd ?? null,
    });
  },
  async vision2ValidateModel(modelId: string, declaredVision: boolean): Promise<void> {
    requireTauri();
    return invoke("vision2_validate_model", { modelId, declaredVision });
  },
  async vision2ToggleHud(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision2_toggle_hud");
  },
  async vision2GetMessages(
    sessionId?: string | null
  ): Promise<import("./types").ConversationMessageRecord[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision2_get_messages", { sessionId: sessionId ?? null });
  },
  async vision2NewSession(): Promise<string> {
    requireTauri();
    return invoke("vision2_new_session");
  },
  async vision2GetTasks(): Promise<Record<string, unknown>[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision2_get_tasks");
  },
  async vision2CancelActive(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision2_cancel_active");
  },
  async listCliRuntimes(): Promise<import("./types").CliRuntimeDiscovery[]> {
    if (!isTauriRuntime()) return [];
    return invoke("list_cli_runtimes");
  },
  async vision2GetCaptureStats(): Promise<import("./types").VisionCaptureStats | null> {
    if (!isTauriRuntime()) return null;
    return invoke("vision2_get_capture_stats");
  },
  async vision2SetResourceProfile(
    profile: "low_resource" | "balanced" | "high_performance"
  ): Promise<import("./types").VisionCaptureStats | null> {
    if (!isTauriRuntime()) return null;
    return invoke("vision2_set_resource_profile", { profile });
  },
  async vision2GetResourceProfile(): Promise<string> {
    if (!isTauriRuntime()) return "balanced";
    return invoke("vision2_get_resource_profile");
  },
  async vision2ListProviders(): Promise<import("./types").VisionProviderOption[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision2_list_providers");
  },
  async vision2DiscoverCliModels(
    runtimeId: string
  ): Promise<import("./types").CliModelDiscoveryReply> {
    requireTauri();
    return invoke("vision2_discover_cli_models", { runtimeId });
  },
  async vision2SetHudVisible(visible: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision2_set_hud_visible", { visible });
  },
  async vision2SetHudPillRect(
    x: number,
    y: number,
    width: number,
    height: number
  ): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("vision2_set_hud_pill_rect", { x, y, width, height });
  },
  async vision2ListMemory(
    query?: string | null,
    category?: string | null
  ): Promise<import("./types").VisionMemoryItem[]> {
    if (!isTauriRuntime()) return [];
    return invoke("vision2_list_memory", { query: query ?? null, category: category ?? null });
  },
  async vision2AddMemory(
    category: string,
    content: string,
    pinned = false
  ): Promise<import("./types").VisionMemoryItem> {
    requireTauri();
    return invoke("vision2_add_memory", { category, content, pinned });
  },
  async vision2ToggleMemoryPin(
    itemId: string
  ): Promise<import("./types").VisionMemoryItem | null> {
    if (!isTauriRuntime()) return null;
    return invoke("vision2_toggle_memory_pin", { itemId });
  },
  async vision2DeleteMemory(itemId: string): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision2_delete_memory", { itemId });
  },
  async vision2ClearMemory(): Promise<number> {
    if (!isTauriRuntime()) return 0;
    return invoke("vision2_clear_memory");
  },
  async vision2StopAll(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("vision2_stop_all");
  },

  // === Independent Conversation Workspaces, Memory & Scoped Changes ===
  async cwEnsureWorkspace(
    conversationId: string,
    title: string,
    linkedWorkspacePath?: string | null
  ): Promise<import("./types").ConversationWorkspaceMeta | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_ensure_workspace", {
      conversationId,
      title,
      linkedWorkspacePath: linkedWorkspacePath ?? null,
    });
  },
  async cwGetWorkspace(
    conversationId: string
  ): Promise<import("./types").ConversationWorkspaceMeta | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_get_workspace", { conversationId });
  },
  async cwListWorkspaces(): Promise<import("./types").ConversationWorkspaceMeta[]> {
    if (!isTauriRuntime()) return [];
    return invoke("cw_list_workspaces");
  },
  async cwRenameWorkspace(
    conversationId: string,
    newTitle: string
  ): Promise<import("./types").ConversationWorkspaceMeta | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_rename_workspace", { conversationId, newTitle });
  },
  async cwLinkProject(
    conversationId: string,
    projectPath: string | null
  ): Promise<import("./types").ConversationWorkspaceMeta | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_link_project", { conversationId, projectPath });
  },
  async cwDeleteWorkspace(conversationId: string, deleteFolder: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke("cw_delete_workspace", { conversationId, deleteFolder });
  },
  async cwGetMemory(conversationId: string): Promise<import("./types").ConversationMemory | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_get_memory", { conversationId });
  },
  async cwUpdateMemory(
    conversationId: string,
    patch: Record<string, unknown>
  ): Promise<import("./types").ConversationMemory | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_update_memory", { conversationId, patch });
  },
  async cwClearMemory(conversationId: string): Promise<import("./types").ConversationMemory | null> {
    if (!isTauriRuntime()) return null;
    return invoke("cw_clear_memory", { conversationId });
  },
  async cwGetFileChanges(
    conversationId: string
  ): Promise<import("./types").ConversationFileChange[]> {
    if (!isTauriRuntime()) return [];
    return invoke("cw_get_file_changes", { conversationId });
  },
  async cwRecordFileChange(
    conversationId: string,
    path: string,
    status: string,
    summary?: string | null
  ): Promise<import("./types").ConversationFileChange[]> {
    if (!isTauriRuntime()) return [];
    return invoke("cw_record_file_change", {
      conversationId,
      path,
      status,
      summary: summary ?? null,
    });
  },
  async cwClearFileChanges(conversationId: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("cw_clear_file_changes", { conversationId });
  },
  async cwListFiles(
    conversationId: string,
    subdir?: string | null
  ): Promise<import("./types").WorkspaceFileEntry[]> {
    if (!isTauriRuntime()) return [];
    return invoke("cw_list_files", { conversationId, subdir: subdir ?? null });
  },
  async cwReadFile(conversationId: string, relPath: string): Promise<string> {
    requireTauri();
    return invoke("cw_read_file", { conversationId, relPath });
  },
  async cwWriteFile(
    conversationId: string,
    relPath: string,
    content: string
  ): Promise<import("./types").ConversationFileChange> {
    requireTauri();
    return invoke("cw_write_file", { conversationId, relPath, content });
  },
  async cwDeleteFile(conversationId: string, relPath: string): Promise<void> {
    requireTauri();
    return invoke("cw_delete_file", { conversationId, relPath });
  },
  async cwDiffFile(conversationId: string, relPath: string): Promise<string> {
    if (!isTauriRuntime()) return "";
    return invoke("cw_diff_file", { conversationId, relPath });
  },

  // === Native GitHub OAuth & Extended Git Workspace ===
  async githubOauthLaunchBrowser(): Promise<string> {
    requireTauri();
    return invoke("github_oauth_launch_browser");
  },
  async githubOauthStartDevice(clientId?: string | null): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_oauth_start_device", { clientId: clientId ?? null });
  },
  async githubOauthPollDevice(
    clientId: string,
    deviceCode: string
  ): Promise<{ status: string }> {
    requireTauri();
    return invoke("github_oauth_poll_device", { clientId, deviceCode });
  },
  async githubDisconnect(): Promise<string> {
    requireTauri();
    return invoke("github_disconnect");
  },
  async githubCreateRepo(input: {
    name: string;
    description?: string | null;
    isPrivate: boolean;
    initReadme: boolean;
    gitignoreTemplate?: string | null;
    licenseTemplate?: string | null;
  }): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_create_repo", {
      name: input.name,
      description: input.description ?? null,
      isPrivate: input.isPrivate,
      initReadme: input.initReadme,
      gitignoreTemplate: input.gitignoreTemplate ?? null,
      licenseTemplate: input.licenseTemplate ?? null,
    });
  },
  async githubPublishLocalRepo(input: {
    localPath: string;
    name: string;
    description?: string | null;
    isPrivate: boolean;
  }): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_publish_local_repo", {
      localPath: input.localPath,
      name: input.name,
      description: input.description ?? null,
      isPrivate: input.isPrivate,
    });
  },
  async githubPrFiles(repo: string, prNumber: number): Promise<Record<string, unknown>[]> {
    if (!isTauriRuntime()) return [];
    return invoke("github_pr_files", { repo, prNumber });
  },
  async githubMergePr(
    repo: string,
    prNumber: number,
    method: "squash" | "merge" | "rebase",
    confirmed: boolean
  ): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_merge_pr", { repo, prNumber, method, confirmed });
  },
  async githubCreateIssue(
    repo: string,
    title: string,
    body: string,
    labels: string[]
  ): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_create_issue", { repo, title, body, labels });
  },
  async githubEditIssue(input: {
    repo: string;
    number: number;
    title?: string | null;
    body?: string | null;
    addLabels?: string[];
    assignees?: string[];
  }): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_edit_issue", {
      repo: input.repo,
      number: input.number,
      title: input.title ?? null,
      body: input.body ?? null,
      addLabels: input.addLabels ?? [],
      assignees: input.assignees ?? [],
    });
  },
  async githubSetIssueState(
    repo: string,
    number: number,
    closed: boolean
  ): Promise<Record<string, unknown>> {
    requireTauri();
    return invoke("github_set_issue_state", { repo, number, closed });
  },
  async gitWsStatus(path: string): Promise<import("./types").GitRepoStatus | null> {
    if (!isTauriRuntime()) return null;
    return invoke("git_ws_status", { path });
  },
  async gitWsInit(path: string): Promise<string> {
    requireTauri();
    return invoke("git_ws_init", { path });
  },
  async gitWsStage(path: string, files: string[], unstage: boolean): Promise<void> {
    requireTauri();
    return invoke("git_ws_stage", { path, files, unstage });
  },
  async gitWsDiscardFile(path: string, file: string, confirmed: boolean): Promise<void> {
    requireTauri();
    return invoke("git_ws_discard_file", { path, file, confirmed });
  },
  async gitWsCommit(path: string, message: string): Promise<string> {
    requireTauri();
    return invoke("git_ws_commit", { path, message });
  },
  async gitWsRemoteOp(
    path: string,
    op: "fetch" | "pull" | "push" | "push_upstream" | "sync"
  ): Promise<string> {
    requireTauri();
    return invoke("git_ws_remote_op", { path, op });
  },
  async gitWsDiff(path: string, file?: string | null, staged = false): Promise<string> {
    if (!isTauriRuntime()) return "";
    return invoke("git_ws_diff", { path, file: file ?? null, staged });
  },
  async gitWsCommits(
    path: string,
    limit = 20
  ): Promise<import("./types").GitCommitItem[]> {
    if (!isTauriRuntime()) return [];
    return invoke("git_ws_commits", { path, limit });
  },
  async gitWsBranches(path: string): Promise<import("./types").GitBranchInfo[]> {
    if (!isTauriRuntime()) return [];
    return invoke("git_ws_branches", { path });
  },
  async gitWsCreateBranch(path: string, name: string, checkout = true): Promise<string> {
    requireTauri();
    return invoke("git_ws_create_branch", { path, name, checkout });
  },
  async gitWsSwitchBranch(path: string, name: string): Promise<string> {
    requireTauri();
    return invoke("git_ws_switch_branch", { path, name });
  },
  async gitWsRenameBranch(path: string, oldName: string, newName: string): Promise<void> {
    requireTauri();
    return invoke("git_ws_rename_branch", { path, oldName, newName });
  },
  async gitWsDeleteBranch(path: string, name: string, confirmed: boolean): Promise<void> {
    requireTauri();
    return invoke("git_ws_delete_branch", { path, name, confirmed });
  },
  async gitWsMergeBranch(path: string, source: string): Promise<string> {
    requireTauri();
    return invoke("git_ws_merge_branch", { path, source });
  },
  async gitWsBranchDiff(path: string, base: string, compare: string): Promise<string> {
    if (!isTauriRuntime()) return "";
    return invoke("git_ws_branch_diff", { path, base, compare });
  },
};
