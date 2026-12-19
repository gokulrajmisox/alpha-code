import { useMemo, useState } from "react";
import {
  Bot,
  GitFork,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  Send,
  Square,
  UserCheck,
} from "lucide-react";
import { AnimatedContent, ShinyText } from "../components/alpha-motion";
import { AgentRelay, ContextMeter } from "../components/react-bits";
import {
  Button,
  EmptyState,
  Input,
  PageHeader,
  Panel,
  ProgressBar,
  StatusBadge,
  ToggleSwitch,
} from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { AgentRecord } from "../lib/types";
import { formatNumber, friendlyAgentStatus } from "../lib/utils";

export default function AgentsPage() {
  const { agents, settings, refreshAgents, pushToast, askConfirm, setRoute } = useAppStore();
  const [advanced, setAdvanced] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  const list = agents?.agents ?? [];
  const tasks = agents?.tasks ?? [];
  const selected: AgentRecord | null = useMemo(
    () => list.find((a) => a.id === selectedId) ?? list[0] ?? null,
    [list, selectedId]
  );

  const tokenItems = useMemo(() => {
    if (!selected) return [];
    const items: { label: string; tokens: number }[] = [];
    if (selected.context_tokens != null) items.push({ label: "Context", tokens: selected.context_tokens });
    if (selected.output_tokens != null) items.push({ label: "Output", tokens: selected.output_tokens });
    return items;
  }, [selected]);

  const handleControl = async (
    agent: AgentRecord,
    action: "pause" | "resume" | "cancel" | "retry" | "reassign",
    note?: string
  ) => {
    setBusy(true);
    try {
      const res = await alphaIpc.controlAgent(agent.id, action, note);
      pushToast({
        title: res.ok ? `Action sent: ${action}` : "Action not available",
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

  return (
    <div className="mx-auto max-w-6xl px-6 py-8">
      <PageHeader
        eyebrow="Multi-Agent"
        title="Agent Center"
        description="See what agents are working on in plain language. Toggle Advanced view to inspect task dependencies."
        actions={
          <>
            <div className="flex items-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3">
              <ToggleSwitch
                checked={advanced}
                onChange={setAdvanced}
                label="Advanced view"
              />
            </div>
            <Button variant="secondary" size="sm" onClick={() => void refreshAgents()}>
              <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
              Refresh
            </Button>
          </>
        }
      />

      {list.length === 0 ? (
        <EmptyState
          icon={<Bot className="h-5 w-5" aria-hidden="true" />}
          title={
            agents?.connection === "offline"
              ? "Backend is offline"
              : "No agents are running right now"
          }
          description={
            agents?.connection === "offline"
              ? "Open ALPHA CODE inside the Tauri desktop app to connect to live agent sessions."
              : "ALPHA CODE reads real sessions from ~/.alpha/state/swarm/. Start a task from Home when you are ready."
          }
          action={
            <Button variant="primary" onClick={() => setRoute("home")}>
              Go to Home
            </Button>
          }
        />
      ) : (
        <AnimatedContent className="grid grid-cols-1 gap-5 lg:grid-cols-3">
          {/* Agent Cards */}
          <div className="space-y-2.5 lg:col-span-2">
            {list.map((agent) => {
              const st = friendlyAgentStatus(agent.status);
              const isSelected = selected?.id === agent.id;
              return (
                <button
                  key={agent.id}
                  type="button"
                  onClick={() => setSelectedId(agent.id)}
                  className={`w-full rounded-[var(--radius-md)] border p-4 text-left transition-colors cursor-pointer ${
                    isSelected
                      ? "border-[var(--accent)] bg-[var(--bg-elevated)]"
                      : "border-[var(--border)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                  }`}
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[14.5px] font-medium text-[var(--text-primary)]">
                          {agent.label}
                        </span>
                        <span className="rounded-[5px] border border-[var(--border-subtle)] bg-[var(--bg-app)] px-1.5 py-0.5 text-[10.5px] capitalize text-[var(--text-secondary)]">
                          {agent.role}
                        </span>
                      </div>
                      <p className="mt-1 line-clamp-2 text-[13px] text-[var(--text-secondary)]">
                        {agent.assigned_task ?? "Standing by for instructions"}
                      </p>
                    </div>
                    <StatusBadge tone={st.tone}>
                      {agent.status === "working" ? <ShinyText text={st.label} /> : st.label}
                    </StatusBadge>
                  </div>

                  {agent.progress_pct != null && (
                    <div className="mt-3 space-y-1">
                      <div className="flex justify-between text-[11px] text-[var(--text-tertiary)]">
                        <span>Progress</span>
                        <span className="font-mono">{agent.progress_pct}%</span>
                      </div>
                      <ProgressBar value={agent.progress_pct} tone={st.tone} />
                    </div>
                  )}

                  <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5 text-[11.5px] text-[var(--text-tertiary)]">
                    <span>
                      {agent.provider ?? "Default provider"}
                      {agent.output_tokens != null ? ` · ${formatNumber(agent.output_tokens)} tokens` : ""}
                    </span>
                    {agent.heartbeat_age_secs != null && (
                      <span className="font-mono">Updated {agent.heartbeat_age_secs}s ago</span>
                    )}
                  </div>
                </button>
              );
            })}
          </div>

          {/* Detail Panel */}
          <Panel className="h-fit p-4 space-y-4">
            {selected ? (
              <>
                <div>
                  <h2 className="text-[15px] font-medium text-[var(--text-primary)]">{selected.label}</h2>
                  <p className="text-[12px] text-[var(--text-secondary)]">Role: {selected.role}</p>
                </div>

                <div className="flex flex-wrap gap-1.5">
                  {selected.status === "paused" ? (
                    <Button size="sm" variant="primary" disabled={busy} onClick={() => void handleControl(selected, "resume")}>
                      <Play className="h-3.5 w-3.5" aria-hidden="true" />
                      Resume
                    </Button>
                  ) : (
                    <Button size="sm" variant="secondary" disabled={busy} onClick={() => void handleControl(selected, "pause")}>
                      <Pause className="h-3.5 w-3.5" aria-hidden="true" />
                      Pause
                    </Button>
                  )}
                  <Button size="sm" variant="secondary" disabled={busy} onClick={() => void handleControl(selected, "retry")}>
                    <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
                    Retry
                  </Button>
                  <Button size="sm" variant="secondary" disabled={busy} onClick={() => void handleControl(selected, "reassign")}>
                    <UserCheck className="h-3.5 w-3.5" aria-hidden="true" />
                    Reassign
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy}
                    onClick={() =>
                      askConfirm({
                        title: `Cancel "${selected.label}"?`,
                        description: "Any in-flight work for this agent will be interrupted.",
                        confirmLabel: "Cancel agent",
                        danger: true,
                        onConfirm: () => handleControl(selected, "cancel"),
                      })
                    }
                  >
                    <Square className="h-3.5 w-3.5" aria-hidden="true" />
                    Cancel
                  </Button>
                </div>

                <div className="border-t border-[var(--border-subtle)] pt-3">
                  <label className="mb-1.5 block text-[12px] font-medium text-[var(--text-secondary)]">
                    Send note to agent
                  </label>
                  <form
                    className="flex gap-1.5"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (!message.trim()) return;
                      void handleControl(selected, "reassign", message.trim());
                      setMessage("");
                    }}
                  >
                    <Input
                      value={message}
                      onChange={(e) => setMessage(e.target.value)}
                      placeholder="Clarify instructions…"
                      className="h-8 text-[12px]"
                    />
                    <Button type="submit" size="sm" variant="secondary" disabled={!message.trim() || busy}>
                      <Send className="h-3.5 w-3.5" aria-hidden="true" />
                    </Button>
                  </form>
                </div>

                {tokenItems.length > 0 && (
                  <div className="border-t border-[var(--border-subtle)] pt-3">
                    <ContextMeter
                      title="Token budget"
                      items={tokenItems}
                      limit={settings?.swarm_default_token_budget ?? 200000}
                      showRemaining
                    />
                  </div>
                )}

                {selected.output_tail && (
                  <div className="border-t border-[var(--border-subtle)] pt-3">
                    <p className="mb-1 text-[11.5px] font-medium text-[var(--text-secondary)]">Latest output</p>
                    <pre className="max-h-40 overflow-auto rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-input)] p-2.5 font-mono text-[11px] text-[var(--text-primary)] whitespace-pre-wrap">
                      {selected.output_tail}
                    </pre>
                  </div>
                )}

                {advanced && (
                  <div className="border-t border-[var(--border-subtle)] pt-3 space-y-1.5 font-mono text-[11px] text-[var(--text-tertiary)]">
                    <p>id: {selected.id}</p>
                    <p>swarm: {selected.swarm_id}</p>
                    <p>context_tokens: {selected.context_tokens ?? "n/a"}</p>
                    <p>blocked_by: {selected.blocked_by.join(", ") || "none"}</p>
                  </div>
                )}
              </>
            ) : null}
          </Panel>
        </AnimatedContent>
      )}

      {/* Advanced Agent Relay & DAG Panel (hidden by default!) */}
      {advanced && list.length > 0 && (
        <Panel className="mt-6 p-4">
          <div className="mb-3 flex items-center gap-2">
            <Bot className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
            <h2 className="text-[14px] font-medium text-[var(--text-primary)]">
              Active agent routing ({list.length})
            </h2>
          </div>
          <div className="max-w-xl">
            <AgentRelay
              agents={list.map((a) => ({
                id: a.id,
                name: a.label,
                task: a.role,
              }))}
              colored={false}
              value={selected?.id}
              onChange={setSelectedId}
              label="Coordinator"
            />
          </div>
        </Panel>
      )}

      {advanced && tasks.length > 0 && (
        <Panel className="mt-6 p-4">
          <div className="mb-3 flex items-center gap-2">
            <GitFork className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
            <h2 className="text-[14px] font-medium text-[var(--text-primary)]">
              Task dependencies ({tasks.length})
            </h2>
          </div>
          <div className="grid grid-cols-1 gap-2 md:grid-cols-2 lg:grid-cols-3">
            {tasks.map((t) => (
              <div
                key={`${t.swarm_id}-${t.id}`}
                className="rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-elevated)] p-3 text-[12px]"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{t.id}</span>
                  <span className="rounded bg-[var(--bg-app)] px-1.5 py-0.5 text-[10px] uppercase text-[var(--text-secondary)]">
                    {t.status}
                  </span>
                </div>
                <p className="mt-1 line-clamp-2 text-[var(--text-primary)]">{t.content}</p>
                {t.blocked_by.length > 0 && (
                  <p className="mt-1.5 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                    waits for: {t.blocked_by.join(", ")}
                  </p>
                )}
              </div>
            ))}
          </div>
        </Panel>
      )}
    </div>
  );
}
