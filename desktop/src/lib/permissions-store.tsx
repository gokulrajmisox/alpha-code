import React, { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { alphaIpc, isTauriRuntime } from "./ipc";
import type {
  CapabilityRule,
  ConnectedSwarmAgent,
  PermissionApprovalRequest,
  PermissionAuditEntry,
  PermissionCapability,
  PermissionPolicy,
  PermissionPreset,
  PermissionScope,
  PermissionStateSnapshot,
  SwarmOrchestratorRun,
} from "./types";

export const CAPABILITY_META: {
  id: PermissionCapability;
  label: string;
  description: string;
  group: "standard" | "sensitive";
  destructive?: boolean;
}[] = [
  {
    id: "workspace_read",
    label: "Workspace Read",
    description: "Read files, list folders, and search within the active workspace.",
    group: "standard",
  },
  {
    id: "workspace_write",
    label: "Workspace Write",
    description: "Create and edit files inside the active workspace.",
    group: "standard",
  },
  {
    id: "git_operations",
    label: "Git Operations",
    description: "Stage, commit, checkout, or mutate git repository state.",
    group: "standard",
  },
  {
    id: "file_deletion",
    label: "File Deletion",
    description: "Permanently delete files (destructive — separate from writes).",
    group: "sensitive",
    destructive: true,
  },
  {
    id: "terminal_execution",
    label: "Terminal Execution",
    description: "Run shell commands and subprocesses inside the workspace.",
    group: "sensitive",
  },
  {
    id: "network_access",
    label: "Network Access",
    description: "Make outbound HTTP requests or access remote endpoints.",
    group: "sensitive",
  },
  {
    id: "browser_interaction",
    label: "Browser Interaction",
    description: "Open or automate web browsers and URLs.",
    group: "sensitive",
  },
  {
    id: "dependency_installation",
    label: "Dependency Installation",
    description: "Install or modify packages (npm, pip, cargo, winget).",
    group: "sensitive",
  },
  {
    id: "environment_variable_access",
    label: "Environment Variable Access",
    description: "Inspect host environment variables (sensitive).",
    group: "sensitive",
  },
  {
    id: "external_tool_execution",
    label: "External Tool Execution",
    description: "Invoke MCP servers, CLI agents, or third-party integrations.",
    group: "sensitive",
  },
];

export const PRESET_META: {
  id: PermissionPreset;
  label: string;
  short: string;
  description: string;
}[] = [
  {
    id: "plan_only",
    label: "Plan Only",
    short: "PLAN",
    description: "Read-only inspection and planning. All edits and commands denied.",
  },
  {
    id: "ask_before_actions",
    label: "Ask Before Actions",
    short: "ASK",
    description: "Default least privilege: reads allowed, mutating/sensitive actions ask first.",
  },
  {
    id: "allow_selected_access",
    label: "Allow Selected Access",
    short: "SELECTED",
    description: "Customize each capability individually below.",
  },
  {
    id: "full_control",
    label: "Full Control",
    short: "FULL",
    description: "Explicit opt-in only. Baseline security protections remain locked.",
  },
];

function defaultPolicy(): PermissionPolicy {
  return {
    preset: "ask_before_actions",
    full_control_confirmed: false,
    version: 1,
    rules: {
      workspace_read: "allow",
      workspace_write: "ask",
      file_deletion: "ask",
      terminal_execution: "ask",
      git_operations: "ask",
      network_access: "ask",
      browser_interaction: "ask",
      dependency_installation: "ask",
      environment_variable_access: "ask",
      external_tool_execution: "ask",
    },
  };
}

interface PermissionsContextValue {
  snapshot: PermissionStateSnapshot | null;
  effectivePolicy: PermissionPolicy;
  pendingApprovals: PermissionApprovalRequest[];
  auditLog: PermissionAuditEntry[];
  fullControlConfirmScope: { scope: PermissionScope; scopeId?: string | null } | null;
  alphaSwarmSelected: boolean;
  setAlphaSwarmSelected: (selected: boolean) => void;
  swarmAgents: ConnectedSwarmAgent[];
  swarmRuns: SwarmOrchestratorRun[];
  refreshPermissions: (sessionId?: string | null, workspaceId?: string | null) => Promise<void>;
  refreshAuditLog: () => Promise<void>;
  clearAuditLog: () => Promise<void>;
  refreshSwarm: () => Promise<void>;
  applyPreset: (
    scope: PermissionScope,
    scopeId: string | null | undefined,
    preset: PermissionPreset,
    confirmedFull?: boolean
  ) => Promise<void>;
  confirmFullControl: () => Promise<void>;
  dismissFullControlConfirm: () => void;
  setCapabilityRule: (
    scope: PermissionScope,
    scopeId: string | null | undefined,
    capability: PermissionCapability,
    rule: CapabilityRule
  ) => Promise<void>;
  revokeCapability: (
    scope: PermissionScope,
    scopeId: string | null | undefined,
    capability: PermissionCapability
  ) => Promise<void>;
  revokeAll: (scope: PermissionScope, scopeId?: string | null) => Promise<void>;
  respondApproval: (
    requestId: string,
    approved: boolean,
    rememberScope?: PermissionScope | null
  ) => Promise<void>;
  startSwarmRun: (input: {
    sessionId: string;
    workspaceId?: string | null;
    workingDir?: string | null;
    prompt: string;
    maxParallel?: number;
  }) => Promise<SwarmOrchestratorRun>;
  cancelSwarmRun: (runId: string) => Promise<void>;
}

const PermissionsContext = createContext<PermissionsContextValue | null>(null);

export function PermissionsProvider({ children }: { children: React.ReactNode }) {
  const [snapshot, setSnapshot] = useState<PermissionStateSnapshot | null>(null);
  const [pendingApprovals, setPendingApprovals] = useState<PermissionApprovalRequest[]>([]);
  const [auditLog, setAuditLog] = useState<PermissionAuditEntry[]>([]);
  const [fullControlConfirmScope, setFullControlConfirmScope] = useState<{
    scope: PermissionScope;
    scopeId?: string | null;
  } | null>(null);
  const [alphaSwarmSelected, setAlphaSwarmSelected] = useState(false);
  const [swarmAgents, setSwarmAgents] = useState<ConnectedSwarmAgent[]>([]);
  const [swarmRuns, setSwarmRuns] = useState<SwarmOrchestratorRun[]>([]);
  const [activeIds, setActiveIds] = useState<{ sessionId?: string | null; workspaceId?: string | null }>({});

  const refreshPermissions = useCallback(
    async (sessionId?: string | null, workspaceId?: string | null) => {
      if (sessionId !== undefined || workspaceId !== undefined) {
        setActiveIds({
          sessionId: sessionId ?? null,
          workspaceId: workspaceId ?? null,
        });
      }
      if (!isTauriRuntime()) return;
      try {
        const snap = await alphaIpc.permissionsGetState(
          sessionId ?? activeIds.sessionId,
          workspaceId ?? activeIds.workspaceId
        );
        if (snap) {
          setSnapshot(snap);
          setPendingApprovals(snap.pending_approvals ?? []);
        }
      } catch {
        // ignore transient read error
      }
    },
    [activeIds.sessionId, activeIds.workspaceId]
  );

  const refreshAuditLog = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const entries = await alphaIpc.permissionsGetAuditLog(120);
      setAuditLog(entries);
    } catch {
      // ignore
    }
  }, []);

  const clearAuditLog = useCallback(async () => {
    if (!isTauriRuntime()) return;
    await alphaIpc.permissionsClearAuditLog();
    setAuditLog([]);
  }, []);

  const refreshSwarm = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [agents, runs] = await Promise.all([
        alphaIpc.swarmGetAvailableAgents(),
        alphaIpc.swarmGetActiveRuns(),
      ]);
      setSwarmAgents(agents);
      setSwarmRuns(runs);
    } catch {
      // ignore
    }
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void refreshPermissions();
    void refreshAuditLog();
    void refreshSwarm();

    const unsubs: Array<() => void> = [];
    void listen<PermissionApprovalRequest>("alpha://permission-approval", (ev) => {
      const req = ev.payload;
      if (!req) return;
      setPendingApprovals((prev) =>
        prev.some((p) => p.request_id === req.request_id) ? prev : [req, ...prev]
      );
    }).then((fn) => unsubs.push(fn));

    void listen<string>("alpha://permission-updated", () => {
      void refreshPermissions();
      void refreshAuditLog();
    }).then((fn) => unsubs.push(fn));

    void listen<SwarmOrchestratorRun>("alpha://swarm-event", (ev) => {
      const run = ev.payload;
      if (!run) return;
      setSwarmRuns((prev) => {
        const rest = prev.filter((r) => r.run_id !== run.run_id);
        return [run, ...rest].sort((a, b) => b.updated_at_ms - a.updated_at_ms);
      });
    }).then((fn) => unsubs.push(fn));

    return () => {
      unsubs.forEach((fn) => fn());
    };
  }, [refreshPermissions, refreshAuditLog, refreshSwarm]);

  const applyPreset = useCallback(
    async (
      scope: PermissionScope,
      scopeId: string | null | undefined,
      preset: PermissionPreset,
      confirmedFull = false
    ) => {
      if (preset === "full_control" && !confirmedFull) {
        setFullControlConfirmScope({ scope, scopeId });
        return;
      }
      if (!isTauriRuntime()) {
        // Browser preview fallback keeps interactive UI testable without mutating disk
        const next = defaultPolicy();
        next.preset = preset;
        next.full_control_confirmed = preset === "full_control" && confirmedFull;
        setSnapshot((prev) =>
          prev
            ? { ...prev, effective: next }
            : {
                global: next,
                workspace_id: scopeId ?? null,
                workspace: null,
                session_id: scopeId ?? null,
                session: next,
                effective: next,
                pending_approvals: [],
                session_grants: [],
                workspace_grants: [],
              }
        );
        return;
      }
      await alphaIpc.permissionsSetPreset({
        scope,
        scopeId: scopeId ?? null,
        preset,
        confirmFullControl: confirmedFull,
      });
      await refreshPermissions();
      await refreshAuditLog();
    },
    [refreshPermissions, refreshAuditLog]
  );

  const confirmFullControl = useCallback(async () => {
    const pending = fullControlConfirmScope;
    setFullControlConfirmScope(null);
    if (!pending) return;
    await applyPreset(pending.scope, pending.scopeId, "full_control", true);
  }, [fullControlConfirmScope, applyPreset]);

  const dismissFullControlConfirm = useCallback(() => setFullControlConfirmScope(null), []);

  const setCapabilityRule = useCallback(
    async (
      scope: PermissionScope,
      scopeId: string | null | undefined,
      capability: PermissionCapability,
      rule: CapabilityRule
    ) => {
      if (!isTauriRuntime()) {
        setSnapshot((prev) => {
          const base = prev?.effective ?? defaultPolicy();
          const next: PermissionPolicy = {
            ...base,
            preset: "allow_selected_access",
            full_control_confirmed: false,
            rules: { ...base.rules, [capability]: rule },
            version: base.version + 1,
          };
          return {
            global: next,
            workspace_id: scopeId ?? null,
            workspace: null,
            session_id: scopeId ?? null,
            session: next,
            effective: next,
            pending_approvals: [],
            session_grants: [],
            workspace_grants: [],
          };
        });
        return;
      }
      await alphaIpc.permissionsSetCapability({ scope, scopeId: scopeId ?? null, capability, rule });
      await refreshPermissions();
      await refreshAuditLog();
    },
    [refreshPermissions, refreshAuditLog]
  );

  const revokeCapability = useCallback(
    async (
      scope: PermissionScope,
      scopeId: string | null | undefined,
      capability: PermissionCapability
    ) => {
      if (!isTauriRuntime()) return;
      await alphaIpc.permissionsRevokeCapability({ scope, scopeId: scopeId ?? null, capability });
      await refreshPermissions();
      await refreshAuditLog();
    },
    [refreshPermissions, refreshAuditLog]
  );

  const revokeAll = useCallback(
    async (scope: PermissionScope, scopeId?: string | null) => {
      if (!isTauriRuntime()) {
        await applyPreset(scope, scopeId, "plan_only");
        return;
      }
      await alphaIpc.permissionsRevokeAll({ scope, scopeId: scopeId ?? null });
      await refreshPermissions();
      await refreshAuditLog();
    },
    [applyPreset, refreshPermissions, refreshAuditLog]
  );

  const respondApproval = useCallback(
    async (requestId: string, approved: boolean, rememberScope?: PermissionScope | null) => {
      setPendingApprovals((prev) => prev.filter((r) => r.request_id !== requestId));
      if (!isTauriRuntime()) return;
      await alphaIpc.permissionsRespondApproval({
        requestId,
        approved,
        rememberScope: rememberScope ?? null,
      });
      await refreshPermissions();
      await refreshAuditLog();
    },
    [refreshPermissions, refreshAuditLog]
  );

  const startSwarmRun = useCallback(
    async (input: {
      sessionId: string;
      workspaceId?: string | null;
      workingDir?: string | null;
      prompt: string;
      maxParallel?: number;
    }) => {
      const run = await alphaIpc.swarmStartRun(input);
      setSwarmRuns((prev) => [run, ...prev.filter((r) => r.run_id !== run.run_id)]);
      return run;
    },
    []
  );

  const cancelSwarmRun = useCallback(async (runId: string) => {
    if (!isTauriRuntime()) return;
    await alphaIpc.swarmCancelRun(runId);
    await refreshSwarm();
  }, [refreshSwarm]);

  const effectivePolicy = snapshot?.effective ?? defaultPolicy();

  const value = useMemo<PermissionsContextValue>(
    () => ({
      snapshot,
      effectivePolicy,
      pendingApprovals,
      auditLog,
      fullControlConfirmScope,
      alphaSwarmSelected,
      setAlphaSwarmSelected,
      swarmAgents,
      swarmRuns,
      refreshPermissions,
      refreshAuditLog,
      clearAuditLog,
      refreshSwarm,
      applyPreset,
      confirmFullControl,
      dismissFullControlConfirm,
      setCapabilityRule,
      revokeCapability,
      revokeAll,
      respondApproval,
      startSwarmRun,
      cancelSwarmRun,
    }),
    [
      snapshot,
      effectivePolicy,
      pendingApprovals,
      auditLog,
      fullControlConfirmScope,
      alphaSwarmSelected,
      swarmAgents,
      swarmRuns,
      refreshPermissions,
      refreshAuditLog,
      clearAuditLog,
      refreshSwarm,
      applyPreset,
      confirmFullControl,
      dismissFullControlConfirm,
      setCapabilityRule,
      revokeCapability,
      revokeAll,
      respondApproval,
      startSwarmRun,
      cancelSwarmRun,
    ]
  );

  return <PermissionsContext.Provider value={value}>{children}</PermissionsContext.Provider>;
}

export function usePermissions(): PermissionsContextValue {
  const ctx = useContext(PermissionsContext);
  if (!ctx) throw new Error("usePermissions must be used inside PermissionsProvider");
  return ctx;
}
