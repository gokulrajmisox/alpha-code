import { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  Eye,
  FolderCode,
  FolderOpen,
  GitBranch,
  GitPullRequest,
  Menu,
  MessageSquare,
  PanelLeftOpen,
  PanelRight,
  Users,
} from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout, type WorkspaceMode } from "../lib/layout-store";
import type { ConversationWorkspaceMeta } from "../lib/types";
import { cn } from "../lib/utils";

const MODE_OPTIONS: { id: WorkspaceMode; label: string; icon: React.ReactNode }[] = [
  { id: "chat", label: "Chat", icon: <MessageSquare className="h-3.5 w-3.5" /> },
  { id: "swarm", label: "Alpha Swarm", icon: <Users className="h-3.5 w-3.5" /> },
  { id: "workflow", label: "Workflow", icon: <GitBranch className="h-3.5 w-3.5" /> },
  { id: "vision", label: "Alpha Vision", icon: <Eye className="h-3.5 w-3.5" /> },
  { id: "github", label: "GitHub", icon: <GitPullRequest className="h-3.5 w-3.5" /> },
  { id: "project", label: "Project", icon: <FolderCode className="h-3.5 w-3.5" /> },
];

function formatNum(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(Math.round(n));
}

interface SessionHeaderProps {
  compactNav?: boolean;
  onOpenMobileSidebar?: () => void;
}

export function SessionHeader({ compactNav = false, onOpenMobileSidebar }: SessionHeaderProps) {
  const { projects, activeProjectId, activeConversation, activeConversationId, activeExecution, pushToast } = useAppStore();
  const daemon = useDaemonStore();
  const {
    leftCollapsed,
    rightCollapsed,
    workspaceMode,
    setWorkspaceMode,
    toggleLeftCollapsed,
    toggleRightCollapsed,
    openSettings,
  } = useLayout();

  const [modeOpen, setModeOpen] = useState(false);
  const [creditOpen, setCreditOpen] = useState(false);
  const [chatWsMeta, setChatWsMeta] = useState<ConversationWorkspaceMeta | null>(null);

  const modeWrapRef = useRef<HTMLDivElement | null>(null);
  const creditWrapRef = useRef<HTMLDivElement | null>(null);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const activeChatKey = daemon.activeDaemonSessionId || activeConversationId || "";
  const activeChatTitle = daemon.activeDaemonSessionId
    ? daemon.snapshot?.title || "Active Session"
    : activeConversation?.title || "New Conversation";

  useEffect(() => {
    if (!isTauriRuntime() || !activeChatKey) {
      setChatWsMeta(null);
      return;
    }
    let alive = true;
    const refreshMeta = () => {
      void alphaIpc
        .cwEnsureWorkspace(activeChatKey, activeChatTitle, null)
        .then((meta) => {
          if (alive) setChatWsMeta(meta);
        })
        .catch(() => {
          if (alive) setChatWsMeta(null);
        });
    };
    refreshMeta();
    window.addEventListener("alpha-chat-workspace-changed", refreshMeta);
    return () => {
      alive = false;
      window.removeEventListener("alpha-chat-workspace-changed", refreshMeta);
    };
  }, [activeChatKey, activeChatTitle]);

  const boundFolderPath = chatWsMeta?.linked_workspace_path || chatWsMeta?.folder_path || activeProject?.path || null;
  const boundFolderLabel = chatWsMeta?.linked_workspace_path
    ? chatWsMeta.linked_workspace_path.split(/[\\/]/).filter(Boolean).pop() || "Linked Project"
    : chatWsMeta?.folder_name || activeProject?.name || null;

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (modeWrapRef.current && !modeWrapRef.current.contains(e.target as Node)) setModeOpen(false);
      if (creditWrapRef.current && !creditWrapRef.current.contains(e.target as Node)) setCreditOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setModeOpen(false);
        setCreditOpen(false);
      }
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const usingDaemon = Boolean(daemon.activeDaemonSessionId);

  const tokenStats = useMemo(() => {
    if (usingDaemon && daemon.snapshot?.last_tokens) {
      const t = daemon.snapshot.last_tokens;
      const input = Number(t.input_tokens ?? t.input ?? 0) || 0;
      const output = Number(t.output_tokens ?? t.output ?? 0) || 0;
      const cached = Number(t.cache_read_input_tokens ?? t.cached_tokens ?? 0) || 0;
      const total = input + output + cached;
      const budget = daemon.snapshot.effective_budget ?? daemon.snapshot.context_cap ?? null;
      return { input, output, cached, total, budget };
    }
    if (activeExecution?.metrics) {
      const input = activeExecution.metrics.input_tokens || 0;
      const output = activeExecution.metrics.output_tokens || 0;
      return {
        input,
        output,
        cached: 0,
        total: input + output,
        budget: daemon.snapshot?.effective_budget ?? daemon.snapshot?.context_cap ?? null,
      };
    }
    return {
      input: 0,
      output: 0,
      cached: 0,
      total: 0,
      budget: daemon.snapshot?.effective_budget ?? null,
    };
  }, [
    usingDaemon,
    daemon.snapshot?.last_tokens,
    daemon.snapshot?.effective_budget,
    daemon.snapshot?.context_cap,
    activeExecution,
  ]);

  const ctxPct =
    tokenStats.budget && tokenStats.budget > 0
      ? Math.min(100, Math.round((tokenStats.total / tokenStats.budget) * 100))
      : null;

  const usageWindows = useMemo(() => {
    const raw = daemon.accountUsage;
    if (!raw || typeof raw !== "object") return [];
    const out: { label: string; pct: number | null; detail: string }[] = [];
    for (const [k, v] of Object.entries(raw)) {
      if (!v || typeof v !== "object") continue;
      const rec = v as Record<string, unknown>;
      const pct =
        typeof rec.used_percent === "number"
          ? rec.used_percent
          : typeof rec.utilization === "number"
            ? rec.utilization * (rec.utilization <= 1 ? 100 : 1)
            : null;
      out.push({
        label: k.replace(/_/g, " "),
        pct: pct !== null ? Math.round(pct) : null,
        detail: String(rec.resets_at ?? rec.status ?? ""),
      });
    }
    return out.slice(0, 4);
  }, [daemon.accountUsage]);

  const primaryUsageWindow = usageWindows[0] ?? null;
  const activeModeMeta = MODE_OPTIONS.find((m) => m.id === workspaceMode) ?? MODE_OPTIONS[0];
  const sessionTitle = usingDaemon
    ? daemon.snapshot?.title || "Active Session"
    : activeConversation?.title || "New Session";

  return (
    <header className="swiss-canvas relative z-20 flex h-12 shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3">
      {/* Left: Sidebar reopen (when collapsed) + Workspace Mode Switcher + Current Session */}
      <div className="flex min-w-0 items-center gap-2">
        {(leftCollapsed || compactNav) && (
          <button
            type="button"
            onClick={() => {
              if (compactNav && onOpenMobileSidebar) onOpenMobileSidebar();
              else toggleLeftCollapsed();
            }}
            title="Open workspace sidebar (Ctrl+B)"
            aria-label="Open workspace sidebar"
            className="btn-tertiary btn-icon shrink-0"
          >
            {compactNav ? <Menu className="h-4 w-4" /> : <PanelLeftOpen className="h-4 w-4" />}
          </button>
        )}

        <div ref={modeWrapRef} className="relative">
          <button
            type="button"
            onClick={() => {
              setModeOpen((v) => !v);
              setCreditOpen(false);
            }}
            aria-expanded={modeOpen}
            title="Switch workspace view"
            className="btn-tertiary btn-sm gap-1.5 text-[var(--text-primary)]"
          >
            <span className="text-[var(--accent)]">{activeModeMeta.icon}</span>
            <span className="font-semibold">{activeModeMeta.label}</span>
            <ChevronDown className="h-3 w-3 text-[var(--text-secondary)]" />
          </button>

          {modeOpen && (
            <div className="swiss-popover absolute left-0 top-[calc(100%+6px)] z-40 w-48 p-1">
              <div className="px-2 py-1 type-eyebrow">Workspace View</div>
              {MODE_OPTIONS.map((m) => {
                const active = workspaceMode === m.id;
                return (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => {
                      setWorkspaceMode(m.id);
                      setModeOpen(false);
                    }}
                    className={cn(
                      "flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left text-[12px] cursor-pointer",
                      active
                        ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                        : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    )}
                  >
                    <span className="flex items-center gap-2">
                      {m.icon}
                      <span>{m.label}</span>
                    </span>
                    {active && <Check className="h-3 w-3" />}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <span aria-hidden="true" className="h-4 w-px bg-[var(--border-subtle)]" />

        <div className="flex min-w-0 items-center gap-2">
          <span className="max-w-[200px] truncate text-[12.5px] font-medium text-[var(--text-primary)]">
            {sessionTitle}
          </span>
          {boundFolderLabel && (
            <button
              type="button"
              onClick={() => {
                if (!boundFolderPath || !isTauriRuntime()) return;
                void alphaIpc.openFileInOs(null, boundFolderPath).catch((err) => {
                  pushToast({ tone: "error", title: "Could not open folder", description: String(err) });
                });
              }}
              title={boundFolderPath ? `Open ${boundFolderPath} in Explorer` : boundFolderLabel}
              className="hidden max-w-[210px] items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:border-[var(--accent)] hover:text-[var(--accent)] md:inline-flex cursor-pointer"
            >
              <FolderOpen className="h-3 w-3 shrink-0" />
              <span className="truncate">{boundFolderLabel}</span>
            </button>
          )}
        </div>
      </div>

      {/* Right: Context Usage · Credit Consumption · Optional Right-Panel Toggle */}
      <div className="flex shrink-0 items-center gap-1">
        <span
          title="Context window token utilization"
          className="hidden px-2 font-mono text-[11px] text-[var(--text-secondary)] sm:inline-flex"
        >
          {ctxPct !== null
            ? `${ctxPct}% CTX`
            : tokenStats.budget
              ? `${formatNum(tokenStats.budget)} CTX`
              : `${formatNum(tokenStats.total)} CTX`}
        </span>

        <span aria-hidden="true" className="mx-0.5 hidden h-4 w-px bg-[var(--border-subtle)] sm:block" />

        <div ref={creditWrapRef} className="relative">
          <button
            type="button"
            onClick={() => {
              setCreditOpen((v) => !v);
              setModeOpen(false);
              if (usingDaemon && isTauriRuntime()) void daemon.refreshUsage();
            }}
            aria-expanded={creditOpen}
            title="Provider credits & usage"
            className="btn-tertiary btn-sm font-mono text-[11px]"
          >
            {primaryUsageWindow?.pct != null
              ? `QUOTA ${100 - primaryUsageWindow.pct}%`
              : `${formatNum(tokenStats.total)} TOK`}
          </button>

          {creditOpen && (
            <div className="swiss-popover absolute right-0 top-[calc(100%+6px)] z-40 w-72 p-3">
              <div className="mb-2 flex items-center justify-between">
                <span className="type-eyebrow">Usage & Credits</span>
                <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                  {usingDaemon ? "Live" : "Session"}
                </span>
              </div>

              <div className="space-y-2.5">
                <div className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
                  <div className="flex items-baseline justify-between">
                    <span className="type-eyebrow">Session Tokens</span>
                    <span className="font-mono text-[13px] font-semibold">
                      {formatNum(tokenStats.total)}
                    </span>
                  </div>
                  <div className="mt-1.5 flex justify-between font-mono text-[10.5px] text-[var(--text-secondary)]">
                    <span>In: {formatNum(tokenStats.input)}</span>
                    <span>Out: {formatNum(tokenStats.output)}</span>
                  </div>
                </div>

                {usageWindows.length > 0 ? (
                  <div className="space-y-1.5">
                    <div className="type-eyebrow">Reported Quota</div>
                    {usageWindows.map((w) => (
                      <div
                        key={w.label}
                        className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2"
                      >
                        <div className="flex justify-between font-mono text-[10.5px]">
                          <span className="capitalize font-medium">{w.label}</span>
                          <span className="text-[var(--text-secondary)]">
                            {w.pct !== null ? `${w.pct}% used` : w.detail || "active"}
                          </span>
                        </div>
                        {w.pct !== null && (
                          <div className="mt-1.5 h-1 w-full bg-[var(--border-subtle)]">
                            <div
                              className="h-full bg-[var(--accent)]"
                              style={{ width: `${Math.min(100, w.pct)}%` }}
                            />
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="border border-dashed border-[var(--border-subtle)] p-2.5 text-[11px] leading-[1.45] text-[var(--text-secondary)]">
                    Account credits appear here when reported by your active provider.
                  </div>
                )}

                <button
                  type="button"
                  onClick={() => {
                    setCreditOpen(false);
                    openSettings("credits");
                  }}
                  className="btn-secondary btn-sm w-full"
                >
                  Inspect Full Usage
                </button>
              </div>
            </div>
          )}
        </div>

        <span aria-hidden="true" className="mx-0.5 h-4 w-px bg-[var(--border-subtle)]" />

        <button
          type="button"
          onClick={toggleRightCollapsed}
          data-active={!rightCollapsed}
          title="Toggle inspector panel (Ctrl+I)"
          aria-label="Toggle inspector panel"
          className="btn-tertiary btn-icon"
        >
          <PanelRight className="h-4 w-4" />
        </button>
      </div>
    </header>
  );
}
