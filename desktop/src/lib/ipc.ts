import { invoke } from "@tauri-apps/api/core";
import type {
  ActivityEvent,
  AgentsSnapshot,
  AppSettings,
  AttachmentMetadata,
  CreateProjectInput,
  FileEntry,
  FileReadResult,
  ProjectRecord,
  PromptSubmission,
  PromptSubmitResult,
  RuntimeOverview,
  SaveSettingsInput,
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

  async getAgentsSnapshot(): Promise<AgentsSnapshot> {
    if (!isTauriRuntime()) {
      return {
        connection: "offline",
        agents: [],
        tasks: [],
        swarms_loaded: 0,
        raw_events_count: 0,
      };
    }
    return invoke<AgentsSnapshot>("get_agents_snapshot");
  },

  async controlAgent(
    agentId: string,
    action: "pause" | "resume" | "cancel" | "retry" | "reassign",
    note?: string
  ): Promise<{ ok: boolean; message: string }> {
    requireTauri();
    return invoke<{ ok: boolean; message: string }>("control_agent", {
      agentId,
      action,
      note: note ?? null,
    });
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
};
