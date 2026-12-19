import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Bot,
  ChevronDown,
  ChevronRight,
  GitFork,
  MessageSquare,
  Play,
  RefreshCw,
  RotateCcw,
  Send,
  Square,
  UserCheck,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { AgentRelay, ContextMeter } from "../components/react-bits";
import { AgentComposer } from "../components/studio";
import {
  Button,
  EmptyState,
  Input,
  PageHeader,
  ProgressBar,
  StatusBadge,
  ToggleSwitch,
} from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type {
  AgentControlAction,
  AgentDetailSnapshot,
  AgentRecord,
  AgentRoleProfile,
} from "../lib/types";
import { cn, formatNumber, friendlyAgentStatus } from "../lib/utils";

export default function AgentsPage() {
  const {
    agents,
    settings,
    executions,
    selectedAgentId: selectedId,
    setSelectedAgentId: setSelectedId,
    setSelectedExecutionId,
    refreshAgents,
    pushToast,
    askConfirm,
    setRoute,
  } = useAppStore();
  const reduced = useReducedMotion();
  const [advanced, setAdvanced] = useState(false);
  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(null);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [reconnecting, setReconnecting] = useState(false);
  const [detail, setDetail] = useState<AgentDetailSnapshot | null>(null);
  const [profiles, setProfiles] = useState<AgentRoleProfile[]>([]);

  const list = agents?.agents ?? [];
  const tasks = agents?.tasks ?? [];
  const traffic = agents?.traffic ?? [];
  const sharedContext = agents?.shared_context ?? [];
  const planStatus = agents?.plan_status ?? null;
  const liveDaemon = Boolean(agents?.live_daemon);

  const selected: AgentRecord | null = useMemo(
    () => list.find((a) => a.id === selectedId) ?? list[0] ?? null,
    [list, selectedId]
  );

  useEffect(() => {
    if (!isTauriRuntime() || !selected?.id || !liveDaemon) {
      setDetail(null);
      return;
    }
    let cancelled = false;
    void alphaIpc
      .getAgentDetail(selected.id)
      .then((snap) => {
        if (!cancelled) setDetail(snap);
      })
      .catch(() => {
        if (!cancelled) setDetail(null);
      });
    return () => {
      cancelled = true;
    };
  }, [selected?.id, liveDaemon]);

  useEffect(() => {
    if (!advanced || !isTauriRuntime()) return;
    let cancelled = false;
    void alphaIpc
      .listAgentProfiles()
      .then((p) => {
        if (!cancelled) setProfiles(p);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [advanced]);

  const tokenItems = useMemo(() => {
    if (!selected) return [];
    const items: { label: string; tokens: number }[] = [];
    if (selected.context_tokens != null) items.push({ label: "Context", tokens: selected.context_tokens });
    if (selected.output_tokens != null) items.push({ label: "Output", tokens: selected.output_tokens });
    return items;
  }, [selected]);

  const handleReconnect = async () => {
    if (!isTauriRuntime()) return;
    setReconnecting(true);
    try {
      const st = await alphaIpc.daemonReconnect();
      await refreshAgents();
      pushToast({
        title: st.connected ? "Connected to alpha daemon" : "Daemon unavailable",
        description: st.connected
          ? `${st.server_name ?? "daemon"} (pid ${st.pid ?? "?"}) · ${st.swarm_count} swarm(s)`
          : st.last_error ?? "No live daemon responded on Named Pipe.",
        tone: st.connected ? "success" : "warning",
      });
    } catch (e) {
      pushToast({ title: "Reconnect failed", description: String(e), tone: "error" });
    } finally {
      setReconnecting(false);
    }
  };

  const handleControl = async (
    agent: AgentRecord,
    action: AgentControlAction,
    note?: string,
    taskId?: string,
    force?: boolean
  ) => {
    setBusy(true);
    try {
      const res = await alphaIpc.controlAgent(agent.id, action, note, taskId, force);
      pushToast({
        title: res.ok ? `Action sent: ${action}` : "Action rejected",
        description: res.message,
        tone: res.ok ? "success" : "warning",
      });
      await refreshAgents();
    } catch (e) {
      pushToast({ title: "Could not control agent", description: String(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const handleSendMessage = async (agent: AgentRecord, body: string) => {
    setBusy(true);
    try {
      const res = await alphaIpc.sendAgentMessage(agent.id, body, "wake", body.slice(0, 80));
      pushToast({
        title: res.ok ? "Message delivered" : "Message not delivered",
        description: res.message,
        tone: res.ok ? "success" : "warning",
      });
      await refreshAgents();
    } catch (e) {
      pushToast({ title: "Could not send message", description: String(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mx-auto max-w-[1140px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="Control Center"
        title="Agents"
        description="Structured execution timeline for orchestrator and worker sessions. Toggle Advanced view to inspect routing and dependencies."
        actions={
          <>
            <StatusBadge tone={liveDaemon ? "success" : "neutral"}>
              {liveDaemon ? "Live daemon" : "Snapshot / offline"}
            </StatusBadge>
            <div className="flex items-center px-1">
              <ToggleSwitch checked={advanced} onChange={setAdvanced} label="Advanced" />
            </div>
            {isTauriRuntime() && (
              <Button variant="secondary" size="sm" disabled={reconnecting} onClick={() => void handleReconnect()}>
                {reconnecting ? "Connecting…" : "Reconnect"}
              </Button>
            )}
            <Button variant="secondary" size="sm" onClick={() => void refreshAgents()}>
              <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
              Refresh
            </Button>
          </>
        }
      />

      {list.length === 0 ? (
        <div className="space-y-6">
          <EmptyState
            icon={<Bot className="h-4 w-4" aria-hidden="true" />}
            title={
              agents?.connection === "offline"
                ? "Runtime disconnected"
                : "No active agent sessions"
            }
            description={
              agents?.connection === "offline"
                ? "Launch inside the Tauri desktop shell to stream live swarm state from ~/.alpha/state/swarm/."
                : "Start a task from Home to dispatch an orchestrator and worker agents here."
            }
            action={
              <Button variant="primary" onClick={() => setRoute("home")}>
                Go to Home
              </Button>
            }
          />
          {executions.length > 0 && (
            <section className="border-t border-[var(--border)] pt-4" aria-label="Harness executions">
              <div className="mb-3 flex items-center justify-between">
                <span className="type-eyebrow">Recent harness executions ({executions.length})</span>
              </div>
              <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                {executions.slice(0, 8).map((ex) => (
                  <button
                    key={ex.id}
                    type="button"
                    onClick={() => {
                      setSelectedExecutionId(ex.id);
                      setRoute("activity");
                    }}
                    className="flex w-full items-center justify-between gap-4 px-2 py-2.5 text-left hover:bg-[var(--bg-surface)] cursor-pointer transition-colors"
                  >
                    <span className="min-w-0">
                      <span className="block truncate text-[13px] font-medium text-[var(--text-primary)]">
                        {ex.prompt}
                      </span>
                      <span className="block truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                        {ex.agent_role ?? "executor"} · {ex.provider_id ?? "—"} / {ex.model_id ?? "—"} · {ex.stage_label}
                      </span>
                    </span>
                    <StatusBadge
                      tone={
                        ex.status === "COMPLETED"
                          ? "success"
                          : ex.status === "FAILED" || ex.status === "TIMED_OUT"
                            ? "error"
                            : ex.status === "CANCELLED" || ex.status === "BUDGET_EXCEEDED"
                              ? "warning"
                              : "neutral"
                      }
                      dot
                    >
                      {ex.status}
                    </StatusBadge>
                  </button>
                ))}
              </div>
            </section>
          )}
        </div>
      ) : (
        <AnimatedContent className="grid grid-cols-1 gap-8 lg:grid-cols-[minmax(0,1fr)_316px]">
          {/* Engineering Execution Timeline (no nested card soup) */}
          <div className="min-w-0">
            <div className="flex items-center justify-between border-b border-[var(--border)] pb-2 text-[11px] font-mono uppercase tracking-[0.1em] text-[var(--text-tertiary)]">
              <span>Agent / Assignment</span>
              <span>Status</span>
            </div>

            <ul className="divide-y divide-[var(--border-subtle)] border-b border-[var(--border-subtle)]">
              {list.map((agent) => {
                const st = friendlyAgentStatus(agent.status);
                const isSelected = selected?.id === agent.id;
                const isExpanded = expandedId === agent.id;
                return (
                  <li key={agent.id} className={cn(isSelected && "bg-[var(--bg-surface)]")}>
                    <div className="relative flex items-start gap-3 px-2 py-3.5">
                      {isSelected && (
                        <span
                          aria-hidden="true"
                          className="absolute left-0 top-2 bottom-2 w-[2px] rounded-full bg-[var(--accent)]"
                        />
                      )}
                      <button
                        type="button"
                        onClick={() => setExpandedId(isExpanded ? null : agent.id)}
                        aria-expanded={isExpanded}
                        aria-label={`${isExpanded ? "Collapse" : "Expand"} ${agent.label}`}
                        className="mt-0.5 rounded p-0.5 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        {isExpanded ? (
                          <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
                        ) : (
                          <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
                        )}
                      </button>

                      <button
                        type="button"
                        onClick={() => setSelectedId(agent.id)}
                        className="min-w-0 flex-1 text-left cursor-pointer"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex min-w-0 items-baseline gap-2.5">
                            <span className="truncate text-[14px] font-medium text-[var(--text-primary)]">
                              {agent.label}
                            </span>
                            <span className="font-mono text-[10.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                              {agent.role}
                            </span>
                          </div>
                          <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                        </div>

                        <p className="mt-1 line-clamp-2 text-[13px] text-[var(--text-secondary)]">
                          {agent.assigned_task ?? "Standing by for instructions"}
                        </p>

                        <div className="mt-2 flex flex-wrap items-center gap-3 font-mono text-[11px] text-[var(--text-tertiary)]">
                          <span>{agent.provider ?? "default provider"}</span>
                          {agent.output_tokens != null && <span>{formatNumber(agent.output_tokens)} tok</span>}
                          {agent.heartbeat_age_secs != null && <span>{agent.heartbeat_age_secs}s ago</span>}
                          {agent.blocked_by.length > 0 && <span>waits: {agent.blocked_by.join(", ")}</span>}
                        </div>

                        {agent.progress_pct != null && (
                          <div className="mt-2.5 max-w-[260px]">
                            <ProgressBar value={agent.progress_pct} tone="accent" />
                          </div>
                        )}
                      </button>
                    </div>

                    <AnimatePresence initial={false}>
                      {isExpanded && (
                        <motion.div
                          initial={reduced ? false : { height: 0, opacity: 0 }}
                          animate={{ height: "auto", opacity: 1 }}
                          exit={reduced ? undefined : { height: 0, opacity: 0 }}
                          transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
                          className="overflow-hidden"
                        >
                          <div className="border-t border-[var(--border-subtle)] bg-[var(--bg-app)] px-9 py-3 text-[12px] space-y-2">
                            <div className="flex flex-wrap gap-4 font-mono text-[11px] text-[var(--text-tertiary)]">
                              <span>id: {agent.id}</span>
                              <span>swarm: {agent.swarm_id}</span>
                              <span>context: {agent.context_tokens ?? "n/a"}</span>
                            </div>
                            {agent.output_tail ? (
                              <pre className="max-h-40 overflow-auto rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 font-mono text-[11px] text-[var(--text-body)] whitespace-pre-wrap">
                                {agent.output_tail}
                              </pre>
                            ) : (
                              <p className="text-[12px] text-[var(--text-tertiary)]">No output recorded yet.</p>
                            )}
                          </div>
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </li>
                );
              })}
            </ul>

            {/* Optional Advanced Routing & Task Dependencies */}
            {advanced && (
              <div className="mt-10 space-y-8 border-t border-[var(--border)] pt-7">
                <div>
                  <h2 className="type-section mb-4 flex items-center gap-2">
                    <Bot className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
                    Routing topology
                  </h2>
                  <div className="max-w-xl space-y-3">
                    <AgentRelay
                      agents={list.map((a) => ({
                        id: a.id,
                        name: a.label,
                        task: a.role,
                      }))}
                      colored={false}
                      value={selected?.id}
                      onChange={setSelectedId}
                      label="Orchestrator"
                    />
                    <div className="border-t border-[var(--border-subtle)] pt-3">
                      <p className="mb-2 flex items-center gap-1.5 font-mono text-[11px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                        <MessageSquare className="h-3.5 w-3.5" aria-hidden="true" />
                        Inter-agent traffic ({traffic.length})
                      </p>
                      {traffic.length === 0 ? (
                        <p className="text-[11.5px] leading-[1.45] text-[var(--text-tertiary)]">
                          No inter-agent communication records recorded in <code className="font-mono">swarm-traffic.json</code> or <code className="font-mono">desktop-comm-log.json</code> yet.
                        </p>
                      ) : (
                        <ul className="max-h-48 divide-y divide-[var(--border-subtle)] overflow-y-auto border-y border-[var(--border-subtle)]">
                          {traffic.slice(0, 30).map((edge) => (
                            <li key={edge.id} className="flex flex-wrap items-baseline justify-between gap-2 py-2 text-[11.5px]">
                              <div className="min-w-0 font-mono text-[var(--text-primary)]">
                                <span>{edge.from}</span>
                                <span className="mx-1.5 text-[var(--text-tertiary)]">→</span>
                                <span>{edge.to}</span>
                                {edge.report && <span className="ml-2 text-[var(--text-tertiary)]">[report]</span>}
                              </div>
                              <div className="flex items-center gap-2 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                                {edge.estimated_tokens != null && <span>{edge.estimated_tokens} tok</span>}
                                <span>{edge.status}</span>
                              </div>
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                  </div>
                </div>

                {planStatus && (
                  <div className="space-y-2">
                    <h2 className="type-section flex items-center gap-2">
                      <GitFork className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
                      Plan graph status (v{planStatus.version})
                    </h2>
                    <div className="flex flex-wrap gap-4 font-mono text-[11px] text-[var(--text-secondary)]">
                      <span>ready: {planStatus.ready_ids.length}</span>
                      <span>active: {planStatus.active_ids.length}</span>
                      <span>blocked: {planStatus.blocked_ids.length}</span>
                      <span>completed: {planStatus.completed_ids.length}</span>
                      <span>failed: {planStatus.failed_ids.length}</span>
                      <span>cycles: {planStatus.cycle_ids.length}</span>
                    </div>
                  </div>
                )}

                {sharedContext.length > 0 && (
                  <div>
                    <h2 className="type-section mb-3">Shared swarm context ({sharedContext.length})</h2>
                    <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                      {sharedContext.slice(0, 20).map((entry) => (
                        <li key={`${entry.from_session}-${entry.key}`} className="py-2 text-[12px]">
                          <p className="font-mono text-[11px] text-[var(--text-primary)]">
                            {entry.key} <span className="text-[var(--text-tertiary)]">by {entry.from_name ?? entry.from_session}</span>
                          </p>
                          <p className="mt-0.5 line-clamp-2 text-[var(--text-secondary)]">{entry.value}</p>
                        </li>
                      ))}
                    </ul>
                  </div>
                )}

                {profiles.length > 0 && (
                  <div>
                    <h2 className="type-section mb-3">Role profiles ({profiles.length})</h2>
                    <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                      {profiles.map((prof) => (
                        <li key={prof.id} className="flex flex-wrap items-baseline justify-between gap-2 py-2 text-[12px]">
                          <div>
                            <span className="font-medium text-[var(--text-primary)]">{prof.name}</span>
                            <span className="ml-2 font-mono text-[10.5px] uppercase text-[var(--text-tertiary)]">{prof.role}</span>
                          </div>
                          <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                            {prof.provider}:{prof.model} · temp {prof.temperature} · retries {prof.max_retries}
                          </span>
                        </li>
                      ))}
                    </ul>
                  </div>
                )}

                {tasks.length > 0 && (
                  <div>
                    <h2 className="type-section mb-3 flex items-center gap-2">
                      <GitFork className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
                      Task dependencies ({tasks.length})
                    </h2>
                    <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                      {tasks.map((t) => {
                        const isTaskSelected = selectedTaskId === `${t.swarm_id}-${t.id}`;
                        return (
                          <li key={`${t.swarm_id}-${t.id}`}>
                            <button
                              type="button"
                              onClick={() =>
                                setSelectedTaskId(isTaskSelected ? null : `${t.swarm_id}-${t.id}`)
                              }
                              aria-expanded={isTaskSelected}
                              className={cn(
                                "flex w-full flex-wrap items-baseline justify-between gap-3 py-2.5 px-2 -mx-2 rounded-[var(--radius-xs)] text-left text-[12.5px] transition-colors cursor-pointer",
                                isTaskSelected ? "bg-[var(--bg-surface)]" : "hover:bg-[var(--bg-surface)]"
                              )}
                            >
                              <div className="flex min-w-0 items-baseline gap-3">
                                <span className="font-mono text-[11px] text-[var(--text-tertiary)]">{t.id}</span>
                                <span className="truncate text-[var(--text-primary)]">{t.content}</span>
                              </div>
                              <div className="flex items-center gap-3 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                                {t.blocked_by.length > 0 && <span>after {t.blocked_by.join(", ")}</span>}
                                <span className="uppercase">{t.status}</span>
                              </div>
                            </button>
                            {isTaskSelected && (
                              <div className="px-2 pb-3 pt-1 font-mono text-[11px] text-[var(--text-secondary)] space-y-1">
                                <p>priority: {t.priority} · assigned: {t.assigned_to ?? "unassigned"}</p>
                                <p>blocked_by: {t.blocked_by.join(", ") || "none"}</p>
                              </div>
                            )}
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Hairline Contextual Detail Column */}
          <aside className="border-t border-[var(--border-subtle)] pt-6 lg:border-t-0 lg:border-l lg:border-[var(--border-subtle)] lg:pl-7 lg:pt-0 space-y-6">
            {selected ? (
              <>
                <div>
                  <span className="type-eyebrow">Selected</span>
                  <h2 className="mt-1.5 text-[17px] font-medium tracking-[-0.02em] text-[var(--text-primary)]">
                    {selected.label}
                  </h2>
                  <p className="mt-0.5 font-mono text-[11.5px] text-[var(--text-tertiary)]">
                    {selected.role}
                  </p>
                </div>

                <div className="flex flex-wrap gap-1.5">
                  <Button size="sm" variant="primary" disabled={busy || !liveDaemon} onClick={() => void handleControl(selected, "wake")}>
                    <Play className="h-3 w-3" aria-hidden="true" />
                    Wake
                  </Button>
                  <Button size="sm" variant="secondary" disabled={busy || !liveDaemon} onClick={() => void handleControl(selected, "resume")}>
                    Resume
                  </Button>
                  <Button size="sm" variant="secondary" disabled={busy || !liveDaemon} onClick={() => void handleControl(selected, "retry")}>
                    <RotateCcw className="h-3 w-3" aria-hidden="true" />
                    Retry
                  </Button>
                  <Button size="sm" variant="secondary" disabled={busy || !liveDaemon} onClick={() => void handleControl(selected, "reassign")}>
                    <UserCheck className="h-3 w-3" aria-hidden="true" />
                    Reassign
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy || !liveDaemon}
                    onClick={() =>
                      askConfirm({
                        title: `Stop "${selected.label}"?`,
                        description: "Sends comm_stop via the daemon Named Pipe (enforces coordinator ownership).",
                        confirmLabel: "Stop agent",
                        danger: true,
                        onConfirm: () => handleControl(selected, "stop"),
                      })
                    }
                  >
                    <Square className="h-3 w-3" aria-hidden="true" />
                    Stop
                  </Button>
                </div>
                <p className="text-[11px] leading-[1.45] text-[var(--text-tertiary)]">
                  {liveDaemon
                    ? "Connected to daemon Named Pipe. Note: TaskControlAction has no 'pause' variant; use Stop (comm_stop) or Wake/Resume/Retry/Reassign."
                    : agents?.daemon_error ?? "Daemon offline. Start `alpha serve` and click Reconnect to control live agents."}
                </p>

                {detail && detail.live && detail.recent_tool_calls.length > 0 && (
                  <div className="border-t border-[var(--border-subtle)] pt-4 space-y-1.5">
                    <span className="type-eyebrow">Recent tool calls</span>
                    <ul className="max-h-40 space-y-1 overflow-y-auto font-mono text-[11px] text-[var(--text-secondary)]">
                      {detail.recent_tool_calls.map((tc, i) => (
                        <li key={`${tc.name}-${i}`} className="truncate">
                          <span className="text-[var(--text-primary)]">{tc.name}</span> {tc.summary}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}

                <div className="border-t border-[var(--border-subtle)] pt-4">
                  <label className="mb-1.5 block text-[12px] text-[var(--text-secondary)]">
                    Send message (comm_message)
                  </label>
                  <form
                    className="flex gap-1.5"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (!message.trim()) return;
                      void handleSendMessage(selected, message.trim());
                      setMessage("");
                    }}
                  >
                    <Input
                      value={message}
                      onChange={(e) => setMessage(e.target.value)}
                      placeholder={liveDaemon ? "Send wake message…" : "Connect daemon first…"}
                      className="text-[12px]"
                    />
                    <Button type="submit" size="sm" variant="secondary" disabled={!message.trim() || busy || !liveDaemon}>
                      <Send className="h-3 w-3" aria-hidden="true" />
                    </Button>
                  </form>
                </div>

                {tokenItems.length > 0 && (
                  <div className="border-t border-[var(--border-subtle)] pt-4">
                    <ContextMeter
                      title="Token budget"
                      items={tokenItems}
                      limit={settings?.swarm_default_token_budget ?? 200000}
                      showRemaining
                    />
                  </div>
                )}
              </>
            ) : null}
          </aside>
        </AnimatedContent>
      )}

      <AgentComposer onToast={pushToast} className="mt-10" />
    </div>
  );
}
