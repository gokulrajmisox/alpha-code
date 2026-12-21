import { useCallback, useEffect, useState } from "react";
import {
  Bot,
  MessageSquarePlus,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Send,
  ShieldCheck,
  Square,
  Trash2,
  Users,
  Zap,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { useDaemonStore } from "../../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { AgentControlAction, AgentRoleProfile, SwarmTrafficFeed } from "../../lib/types";
import { cn } from "../../lib/utils";

interface AgentsWorkspaceProps {
  multiAgent?: boolean;
}

const ROLE_OPTIONS = ["planner", "architect", "researcher", "developer", "reviewer", "vision"];

export function AgentsWorkspace({ multiAgent = false }: AgentsWorkspaceProps) {
  const { agents, refreshAgents, activeProjectId, projects, pushToast } = useAppStore();
  const daemon = useDaemonStore();

  const [profiles, setProfiles] = useState<AgentRoleProfile[]>([]);
  const [traffic, setTraffic] = useState<SwarmTrafficFeed | null>(null);
  const [busy, setBusy] = useState(false);

  // Spawn worker / subagent state
  const [spawnPrompt, setSpawnPrompt] = useState("");
  const [spawnLabel, setSpawnLabel] = useState("");
  const [spawnModel, setSpawnModel] = useState("");
  const [subagentType, setSubagentType] = useState("general");

  // Direct inter-agent message state
  const [msgTarget, setMsgTarget] = useState("");
  const [msgBody, setMsgBody] = useState("");
  const [msgDelivery, setMsgDelivery] = useState<"notify" | "wake" | "interrupt">("wake");

  // Custom agent profile builder
  const [newProfileName, setNewProfileName] = useState("");
  const [newProfileRole, setNewProfileRole] = useState("developer");
  const [newProfileModel, setNewProfileModel] = useState("");

  const activeProject = projects.find((p) => p.id === activeProjectId) ?? null;

  const reload = useCallback(async () => {
    setBusy(true);
    try {
      await refreshAgents();
      if (isTauriRuntime()) {
        const [p, t] = await Promise.all([
          alphaIpc.listAgentProfiles().catch(() => []),
          alphaIpc.getSwarmTraffic().catch(() => null),
        ]);
        setProfiles(p);
        setTraffic(t);
      }
    } finally {
      setBusy(false);
    }
  }, [refreshAgents]);

  useEffect(() => {
    void reload();
  }, [reload]);

  const handleControl = async (agentId: string, action: AgentControlAction) => {
    try {
      const res = await alphaIpc.controlAgent(agentId, action);
      pushToast({
        tone: res.ok ? "success" : "error",
        title: `${action}: ${agentId.slice(0, 12)}`,
        description: res.message,
      });
      await reload();
    } catch (err) {
      pushToast({ tone: "error", title: `Action ${action} failed`, description: String(err) });
    }
  };

  const handleSpawnWorker = async () => {
    if (!daemon.activeDaemonSessionId) {
      pushToast({
        tone: "info",
        title: "Attach to Alpha TUI Engine first",
        description: "Swarm worker spawning runs through the live alpha serve coordinator.",
      });
      return;
    }
    try {
      await alphaIpc.daemonCommSpawn({
        sessionId: daemon.activeDaemonSessionId,
        initialMessage: spawnPrompt.trim() || undefined,
        workingDir: activeProject?.path,
        model: spawnModel.trim() || undefined,
        label: spawnLabel.trim() || undefined,
      });
      setSpawnPrompt("");
      setSpawnLabel("");
      pushToast({ tone: "success", title: "Spawned swarm worker" });
      await reload();
    } catch (err) {
      pushToast({ tone: "error", title: "Spawn failed", description: String(err) });
    }
  };

  const handleRunSubagent = async () => {
    if (!daemon.activeDaemonSessionId || !spawnPrompt.trim()) {
      pushToast({
        tone: "info",
        title: "Enter a task prompt and attach to TUI engine",
      });
      return;
    }
    try {
      await alphaIpc.daemonRunSubagent({
        sessionId: daemon.activeDaemonSessionId,
        prompt: spawnPrompt.trim(),
        subagentType,
        model: spawnModel.trim() || null,
      });
      setSpawnPrompt("");
      pushToast({ tone: "success", title: `Launched ${subagentType} subagent` });
      await reload();
    } catch (err) {
      pushToast({ tone: "error", title: "Subagent launch failed", description: String(err) });
    }
  };

  const handleSendMessage = async () => {
    if (!msgTarget || !msgBody.trim()) return;
    try {
      const res = await alphaIpc.sendAgentMessage(msgTarget, msgBody.trim(), msgDelivery);
      pushToast({
        tone: res.ok ? "success" : "error",
        title: res.ok ? "Message delivered" : "Delivery failed",
        description: res.message,
      });
      if (res.ok) setMsgBody("");
      await reload();
    } catch (err) {
      pushToast({ tone: "error", title: "Send message failed", description: String(err) });
    }
  };

  const handleToggleFeature = async (
    feature: "Swarm" | "Autoreview" | "Autojudge" | "Memory",
    current: boolean | null | undefined
  ) => {
    if (!daemon.activeDaemonSessionId) {
      pushToast({ tone: "info", title: "Attach to Alpha TUI Engine to toggle engine features." });
      return;
    }
    try {
      await alphaIpc.daemonSetFeature(daemon.activeDaemonSessionId, feature, !current);
      pushToast({ tone: "success", title: `${feature} ${!current ? "enabled" : "disabled"}` });
    } catch (err) {
      pushToast({ tone: "error", title: `Toggle ${feature} failed`, description: String(err) });
    }
  };

  const handleSaveProfile = async () => {
    if (!newProfileName.trim()) return;
    try {
      const next = await alphaIpc.saveAgentProfile({
        id: `profile-${Date.now().toString(36)}`,
        name: newProfileName.trim(),
        role: newProfileRole,
        provider: daemon.snapshot?.provider || "openai",
        model: newProfileModel.trim() || daemon.snapshot?.model || "default",
        api_key_ref: null,
        temperature: 0.2,
        context_budget: 128000,
        output_budget: 8192,
        tool_permissions: [],
        mcp_permissions: [],
        max_retries: 2,
        fallback_models: [],
      });
      setProfiles(next);
      setNewProfileName("");
      setNewProfileModel("");
      pushToast({ tone: "success", title: "Saved agent profile" });
    } catch (err) {
      pushToast({ tone: "error", title: "Save profile failed", description: String(err) });
    }
  };

  const liveAgents = agents?.agents ?? [];
  const edges = traffic?.combined_edges ?? [];

  return (
    <div className="flex h-full flex-1 flex-col overflow-y-auto px-4 py-3 space-y-4">
      {/* Header strip */}
      <div className="swiss-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--radius-md)] px-4 py-3">
        <div>
          <div className="type-eyebrow">
            {multiAgent ? "Multi-Agent Swarm Control" : "AI Agent Orchestration"}
          </div>
          <h2 className="mt-0.5 text-[18px] font-semibold tracking-[-0.02em] text-[var(--text-primary)]">
            {liveAgents.length} Live Agents · {agents?.swarms_loaded ?? 0} Swarms
          </h2>
          <p className="text-[12px] text-[var(--text-secondary)]">
            {agents?.live_daemon
              ? `Connected to live Alpha daemon coordinator (${agents.coordinator_session_id?.slice(0, 12) ?? "active"})`
              : agents?.daemon_error || "Attach to Alpha TUI engine to coordinate live agents."}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {(["Swarm", "Autoreview", "Autojudge"] as const).map((feat) => {
            const on =
              feat === "Swarm"
                ? daemon.snapshot?.swarm_enabled
                : feat === "Autoreview"
                  ? daemon.snapshot?.autoreview_enabled
                  : daemon.snapshot?.autojudge_enabled;
            return (
              <button
                key={feat}
                type="button"
                onClick={() => void handleToggleFeature(feat, on)}
                className={cn(
                  "btn-secondary rounded-[var(--radius-sm)] px-3 py-1 font-mono text-[11px] font-medium cursor-pointer",
                  on ? "border-[var(--accent)] text-[var(--accent)]" : "text-[var(--text-secondary)]"
                )}
              >
                {feat}: {on ? "On" : "Off"}
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => void reload()}
            className="btn-secondary inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3 py-1 text-[11.5px] font-medium text-[var(--text-primary)] cursor-pointer"
          >
            <RefreshCw className={cn("h-3.5 w-3.5", busy && "animate-spin")} /> Refresh
          </button>
        </div>
      </div>

      {/* Spawn Worker / Launch Subagent */}
      <div className="swiss-panel rounded-[var(--radius-md)] p-4 space-y-3">
        <div className="flex items-center justify-between">
          <span className="flex items-center gap-2 text-[13px] font-semibold text-[var(--text-primary)]">
            <Users className="h-4 w-4 text-[var(--accent)]" />
            Spawn Swarm Worker or Subagent
          </span>
          <span className="font-mono text-[10.5px] text-[var(--text-secondary)]">
            Shared TUI Engine (`comm_spawn` / `run_subagent`)
          </span>
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <input
            value={spawnLabel}
            onChange={(e) => setSpawnLabel(e.target.value)}
            placeholder="Worker label (optional)"
            className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none focus:border-[var(--accent)]"
          />
          <input
            value={spawnModel}
            onChange={(e) => setSpawnModel(e.target.value)}
            placeholder="Model override (optional)"
            className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none focus:border-[var(--accent)]"
          />
          <select
            value={subagentType}
            onChange={(e) => setSubagentType(e.target.value)}
            className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none focus:border-[var(--accent)]"
          >
            <option value="general">Subagent: General</option>
            <option value="explore">Subagent: Explore</option>
            <option value="plan">Subagent: Planner</option>
            <option value="review">Subagent: Reviewer</option>
          </select>
        </div>

        <div className="flex flex-wrap gap-2">
          <input
            value={spawnPrompt}
            onChange={(e) => setSpawnPrompt(e.target.value)}
            placeholder="Initial task or instruction for the spawned agent…"
            className="h-9 flex-1 min-w-[220px] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3.5 text-[12.5px] outline-none focus:border-[var(--accent)]"
          />
          <button
            type="button"
            onClick={() => void handleSpawnWorker()}
            className="btn-primary inline-flex h-9 items-center gap-1.5 rounded-[var(--radius-sm)] px-4 text-[12px] font-semibold cursor-pointer"
          >
            <Plus className="h-3.5 w-3.5" /> Spawn Worker
          </button>
          <button
            type="button"
            onClick={() => void handleRunSubagent()}
            className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-[var(--radius-sm)] px-4 text-[12px] font-medium text-[var(--text-primary)] hover:border-[var(--accent-border)] cursor-pointer"
          >
            <Zap className="h-3.5 w-3.5 text-[var(--accent)]" /> Run Subagent
          </button>
        </div>
      </div>

      {/* Live Agent Roster */}
      <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
        {liveAgents.length === 0 ? (
          <div className="swiss-panel col-span-full rounded-[var(--radius-md)] p-6 text-center text-[12.5px] text-[var(--text-secondary)]">
            No live swarm agents reported yet. Spawn a worker above or run `/swarm` in Chat.
          </div>
        ) : (
          liveAgents.map((a) => (
            <div
              key={a.id}
              className="swiss-panel flex flex-col justify-between gap-3 rounded-[var(--radius-md)] p-3.5"
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <Bot className="h-4 w-4 shrink-0 text-[var(--accent)]" />
                    <span className="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                      {a.label || a.id.slice(0, 12)}
                    </span>
                    <span className="rounded-[var(--radius-sm)] bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[10px] font-medium text-[var(--accent)]">
                      {a.role}
                    </span>
                  </div>
                  <div className="mt-1 truncate font-mono text-[10.5px] text-[var(--text-secondary)]">
                    {a.provider || "daemon"} · {a.status}
                  </div>
                </div>
                <span
                  className={cn(
                    "h-2.5 w-2.5 shrink-0 rounded-[var(--radius-sm)]",
                    a.status === "working"
                      ? "bg-[var(--success)]"
                      : a.status === "failed"
                        ? "bg-[var(--error)]"
                        : "bg-[var(--warning)]"
                  )}
                />
              </div>

              {a.assigned_task && (
                <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2.5 py-1.5 text-[11.5px] text-[var(--text-primary)]">
                  {a.assigned_task}
                </div>
              )}

              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void handleControl(a.id, "wake")}
                  className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-2.5 py-1 text-[11px] font-medium cursor-pointer"
                >
                  <Play className="h-3 w-3 text-[var(--accent)]" /> Wake
                </button>
                <button
                  type="button"
                  onClick={() => void handleControl(a.id, "retry")}
                  className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-2.5 py-1 text-[11px] font-medium cursor-pointer"
                >
                  <RotateCcw className="h-3 w-3" /> Retry
                </button>
                <button
                  type="button"
                  onClick={() => void handleControl(a.id, "stop")}
                  className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-2.5 py-1 text-[11px] font-medium text-[var(--error)] cursor-pointer"
                >
                  <Square className="h-3 w-3" /> Stop
                </button>
                <button
                  type="button"
                  onClick={() => setMsgTarget(a.id)}
                  className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-2.5 py-1 text-[11px] font-medium cursor-pointer"
                >
                  <MessageSquarePlus className="h-3 w-3 text-[var(--accent)]" /> Message
                </button>
              </div>
            </div>
          ))
        )}
      </div>

      {/* Inter-Agent Communication & Traffic */}
      <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
        <div className="swiss-panel rounded-[var(--radius-md)] p-4 space-y-2.5">
          <div className="type-eyebrow">Direct Agent Handoff / Message</div>
          <div className="flex gap-2">
            <select
              value={msgTarget}
              onChange={(e) => setMsgTarget(e.target.value)}
              className="h-8.5 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none"
            >
              <option value="">Select recipient agent…</option>
              {liveAgents.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.label || a.id.slice(0, 12)} ({a.role})
                </option>
              ))}
            </select>
            <select
              value={msgDelivery}
              onChange={(e) => setMsgDelivery(e.target.value as "notify" | "wake" | "interrupt")}
              className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2.5 text-[11.5px] outline-none"
            >
              <option value="wake">Wake</option>
              <option value="notify">Notify</option>
              <option value="interrupt">Interrupt</option>
            </select>
          </div>
          <div className="flex gap-2">
            <input
              value={msgBody}
              onChange={(e) => setMsgBody(e.target.value)}
              placeholder="Instruction or handoff context…"
              className="h-8.5 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none focus:border-[var(--accent)]"
            />
            <button
              type="button"
              disabled={!msgTarget || !msgBody.trim()}
              onClick={() => void handleSendMessage()}
              className="btn-primary inline-flex h-8.5 items-center gap-1 rounded-[var(--radius-sm)] px-3.5 text-[11.5px] font-semibold cursor-pointer disabled:cursor-not-allowed"
            >
              <Send className="h-3 w-3" /> Send
            </button>
          </div>
        </div>

        <div className="swiss-panel rounded-[var(--radius-md)] p-4 space-y-2">
          <div className="flex items-center justify-between">
            <span className="type-eyebrow">Verified Swarm Traffic ({edges.length})</span>
            <ShieldCheck className="h-3.5 w-3.5 text-[var(--accent)]" />
          </div>
          {edges.length === 0 ? (
            <div className="py-4 text-center text-[11.5px] text-[var(--text-secondary)]">
              No inter-agent communication events recorded yet.
            </div>
          ) : (
            <div className="max-h-40 space-y-1.5 overflow-y-auto">
              {edges.slice(-15).reverse().map((e) => (
                <div
                  key={e.id}
                  className="rounded-[8px] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2.5 py-1.5 text-[11px]"
                >
                  <div className="font-mono font-semibold text-[var(--text-primary)]">
                    {e.from} → {e.to}
                  </div>
                  <div className="truncate text-[var(--text-secondary)]">
                    {e.summary || e.status}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Agent Profiles */}
      <div className="swiss-panel rounded-[var(--radius-md)] p-4 space-y-3">
        <div className="type-eyebrow">Agent Profiles & Role Routing ({profiles.length})</div>
        <div className="flex flex-wrap gap-2">
          <input
            value={newProfileName}
            onChange={(e) => setNewProfileName(e.target.value)}
            placeholder="New profile name"
            className="h-8.5 w-40 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none"
          />
          <select
            value={newProfileRole}
            onChange={(e) => setNewProfileRole(e.target.value)}
            className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none"
          >
            {ROLE_OPTIONS.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
          <input
            value={newProfileModel}
            onChange={(e) => setNewProfileModel(e.target.value)}
            placeholder="Preferred model (optional)"
            className="h-8.5 flex-1 min-w-[160px] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[12px] outline-none"
          />
          <button
            type="button"
            onClick={() => void handleSaveProfile()}
            className="btn-primary h-8.5 rounded-[var(--radius-sm)] px-3.5 text-[11.5px] font-semibold cursor-pointer"
          >
            Save Profile
          </button>
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
          {profiles.map((p) => (
            <div
              key={p.id}
              className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 py-2"
            >
              <div className="min-w-0">
                <div className="truncate text-[12px] font-semibold text-[var(--text-primary)]">
                  {p.name}
                </div>
                <div className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                  {p.role} · {p.model || "default"}
                </div>
              </div>
              <button
                type="button"
                aria-label={`Remove ${p.name}`}
                onClick={async () => {
                  const next = await alphaIpc.removeAgentProfile(p.id);
                  setProfiles(next);
                }}
                className="rounded-[var(--radius-sm)] p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
