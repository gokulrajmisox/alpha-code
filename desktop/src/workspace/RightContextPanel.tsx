import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Bot,
  Brain,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  FileCode2,
  GitBranch,
  GitCommitHorizontal,
  Loader2,
  MoreHorizontal,
  OctagonAlert,
  PanelRightClose,
  RefreshCw,
  ScrollText,
  Shield,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wrench,
  X,
} from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout, type RightPanelTab } from "../lib/layout-store";
import type { FileEntry, GitDiffSnapshot } from "../lib/types";
import { cn } from "../lib/utils";
import { RotateCcw, Save } from "lucide-react";

const PRIMARY_TABS: { id: RightPanelTab; label: string }[] = [
  { id: "code", label: "Code" },
  { id: "diffs", label: "Diff" },
  { id: "timeline", label: "Task" },
];

const SECONDARY_TABS: { id: RightPanelTab; label: string }[] = [
  { id: "agents", label: "Swarm" },
  { id: "workflow", label: "Workflow" },
  { id: "logs", label: "Logs" },
];

function countDiffStats(diff: string): { additions: number; deletions: number } {
  let additions = 0;
  let deletions = 0;
  for (const line of diff.split("\n")) {
    if (line.startsWith("+") && !line.startsWith("+++")) additions += 1;
    else if (line.startsWith("-") && !line.startsWith("---")) deletions += 1;
  }
  return { additions, deletions };
}

function DiffLines({ diff }: { diff: string }) {
  if (!diff.trim()) {
    return (
      <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
        Working tree is clean.
      </div>
    );
  }
  const lines = diff.split("\n");
  return (
    <pre className="max-h-72 overflow-auto rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] p-2 font-mono text-[10.5px] leading-[1.55]">
      {lines.map((line, i) => {
        const isAdd = line.startsWith("+") && !line.startsWith("+++");
        const isDel = line.startsWith("-") && !line.startsWith("---");
        const isHunk = line.startsWith("@@") || line.startsWith("diff --git");
        return (
          <div
            key={i}
            className={cn(
              "px-1.5 whitespace-pre",
              isAdd && "bg-[var(--success)]/12 text-[var(--success)]",
              isDel && "bg-[var(--error)]/12 text-[var(--error)]",
              isHunk && "font-semibold text-[var(--accent)]",
              !isAdd && !isDel && !isHunk && "text-[var(--text-primary)]/85"
            )}
          >
            {line || " "}
          </div>
        );
      })}
    </pre>
  );
}

interface RightContextPanelProps {
  isDrawer?: boolean;
}

export function RightContextPanel({ isDrawer = false }: RightContextPanelProps) {
  const {
    activeProjectId,
    activeExecution,
    executionEvents,
    agents,
    activity,
    clearAllActivity,
    overview,
    vision,
    refreshVision,
    pushToast,
  } = useAppStore();
  const daemon = useDaemonStore();
  const {
    rightTab,
    setRightTab,
    toggleRightCollapsed,
    setWorkspaceMode,
    activePreviewFile,
    activeDiffFile,
    openFileInEditor,
  } = useLayout();

  const [gitSnap, setGitSnap] = useState<GitDiffSnapshot | null>(null);
  const [gitLoading, setGitLoading] = useState(false);
  const [gitError, setGitError] = useState<string | null>(null);
  const [commitMsg, setCommitMsg] = useState("");
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [selectedFile, setSelectedFile] = useState<{ path: string; content: string } | null>(null);
  const [editorDraft, setEditorDraft] = useState("");
  const [editorDirty, setEditorDirty] = useState(false);
  const [editorSaving, setEditorSaving] = useState(false);
  const [editorError, setEditorError] = useState<string | null>(null);
  const [editorLoading, setEditorLoading] = useState(false);
  const [expandedTimelineId, setExpandedTimelineId] = useState<string | null>(null);
  const [stdinReply, setStdinReply] = useState("");
  const [moreTabsOpen, setMoreTabsOpen] = useState(false);

  const loadGitAndFiles = useCallback(async (targetPath?: string | null) => {
    if (!isTauriRuntime() || !activeProjectId) {
      setGitSnap(null);
      setFiles([]);
      return;
    }
    setGitLoading(true);
    setGitError(null);
    try {
      const [diff, dir] = await Promise.all([
        alphaIpc.getWorkspaceGitDiff(activeProjectId, targetPath ?? activeDiffFile ?? null, false).catch((e) => {
          setGitError(String(e));
          return null;
        }),
        alphaIpc.listWorkspaceDir(activeProjectId, "").catch(() => []),
      ]);
      setGitSnap(diff);
      setFiles(dir.slice(0, 40));
    } finally {
      setGitLoading(false);
    }
  }, [activeProjectId, activeDiffFile]);

  // Load real file content when clicking a file in the explorer or chat markdown.
  useEffect(() => {
    if (!activePreviewFile || !activeProjectId || !isTauriRuntime()) return;
    let alive = true;
    setEditorLoading(true);
    setEditorError(null);
    void alphaIpc
      .readWorkspaceFile(activeProjectId, activePreviewFile)
      .then((res) => {
        if (!alive) return;
        setSelectedFile({ path: activePreviewFile, content: res.content });
        setEditorDraft(res.content);
        setEditorDirty(false);
      })
      .catch((err) => {
        if (alive) setEditorError(String(err));
      })
      .finally(() => {
        if (alive) setEditorLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [activePreviewFile, activeProjectId]);

  const handleSaveEditorFile = async () => {
    if (!activeProjectId || !selectedFile || !isTauriRuntime()) return;
    setEditorSaving(true);
    try {
      await alphaIpc.writeWorkspaceFile(activeProjectId, selectedFile.path, editorDraft);
      setSelectedFile({ path: selectedFile.path, content: editorDraft });
      setEditorDirty(false);
      pushToast({ tone: "success", title: `Saved ${selectedFile.path}` });
      void loadGitAndFiles();
    } catch (err) {
      pushToast({ tone: "error", title: "Save failed", description: String(err) });
    } finally {
      setEditorSaving(false);
    }
  };

  useEffect(() => {
    if (rightTab === "diffs" || rightTab === "tools") {
      void loadGitAndFiles(activeDiffFile || null);
    }
  }, [rightTab, activeDiffFile, loadGitAndFiles]);

  const timelineItems = useMemo(() => {
    const items: {
      id: string;
      title: string;
      subtitle: string;
      status: "ok" | "running" | "error" | "pending";
      detail?: string;
    }[] = [];

    if (daemon.activeDaemonSessionId) {
      for (const m of daemon.messages) {
        if (m.tools && m.tools.length > 0) {
          for (const t of m.tools) {
            items.push({
              id: `tool-${t.id}`,
              title: t.name,
              subtitle:
                t.status === "error"
                  ? "Tool failed"
                  : t.status === "running" || t.status === "starting"
                    ? "Executing tool"
                    : "Tool completed",
              status:
                t.status === "error"
                  ? "error"
                  : t.status === "running" || t.status === "starting"
                    ? "running"
                    : "ok",
              detail: [
                t.input ? `Input:\n${t.input}` : "",
                t.error || t.output ? `Result:\n${t.error || t.output}` : "",
              ]
                .filter(Boolean)
                .join("\n\n"),
            });
          }
        }
        if (m.role === "command" && m.command) {
          items.push({
            id: `cmd-${m.id}`,
            title: m.command,
            subtitle: m.ok === false ? "Command error" : "Command executed",
            status: m.ok === false ? "error" : "ok",
            detail: m.content,
          });
        }
      }
      if (daemon.pendingStdin) {
        items.push({
          id: `stdin-${daemon.pendingStdin.request_id}`,
          title: "Approval / Input Required",
          subtitle: daemon.pendingStdin.prompt || "Waiting for user decision",
          status: "pending",
        });
      }
    } else if (activeExecution) {
      const evs = executionEvents[activeExecution.id] ?? [];
      for (const ev of evs) {
        items.push({
          id: `${ev.execution_id}-${ev.sequence_number}`,
          title: ev.event_type,
          subtitle: ev.status,
          status:
            ev.status === "FAILED" || ev.status === "TIMED_OUT" || ev.status === "BUDGET_EXCEEDED"
              ? "error"
              : ev.status === "COMPLETED"
                ? "ok"
                : "running",
          detail: JSON.stringify(ev.payload, null, 2),
        });
      }
    }
    return items.slice(-60).reverse();
  }, [
    daemon.activeDaemonSessionId,
    daemon.messages,
    daemon.pendingStdin,
    activeExecution,
    executionEvents,
  ]);

  const diffStats = useMemo(() => countDiffStats(gitSnap?.diff ?? ""), [gitSnap?.diff]);

  const handleOpenFile = async (relPath: string) => {
    if (!activeProjectId || !isTauriRuntime()) return;
    try {
      const res = await alphaIpc.readWorkspaceFile(activeProjectId, relPath);
      setSelectedFile({ path: relPath, content: res.content });
    } catch (err) {
      pushToast({ tone: "error", title: "Could not read file", description: String(err) });
    }
  };

  const handleCommit = async () => {
    if (!activeProjectId || !commitMsg.trim()) return;
    try {
      await alphaIpc.gitCommitChanges(activeProjectId, commitMsg.trim());
      setCommitMsg("");
      pushToast({ tone: "success", title: "Committed changes" });
      await loadGitAndFiles();
    } catch (err) {
      pushToast({ tone: "error", title: "Commit failed", description: String(err) });
    }
  };

  const todosList = useMemo(() => {
    const raw = daemon.snapshot?.todos;
    if (!raw) return [];
    const arr = Array.isArray(raw.items) ? raw.items : Array.isArray(raw.todos) ? raw.todos : [];
    return arr.filter((x): x is Record<string, unknown> => Boolean(x && typeof x === "object"));
  }, [daemon.snapshot?.todos]);

  const swarmList = useMemo(() => {
    const raw = daemon.snapshot?.swarm_members;
    if (!raw) return [];
    const arr = Array.isArray(raw.members)
      ? raw.members
      : Array.isArray(raw.sessions)
        ? raw.sessions
        : [];
    return arr.filter((x): x is Record<string, unknown> => Boolean(x && typeof x === "object"));
  }, [daemon.snapshot?.swarm_members]);

  const activeSecondary = SECONDARY_TABS.find((t) => t.id === rightTab) ?? null;

  return (
    <aside
      aria-label="Contextual inspector panel"
      className={cn(
        "swiss-surface relative z-10 flex h-full flex-col overflow-hidden",
        isDrawer && "shadow-2xl"
      )}
    >
      {/* Clean Swiss editorial tabs — zero horizontal overflow */}
      <div className="flex h-12 shrink-0 items-center justify-between gap-1 border-b border-[var(--border-subtle)] px-2">
        <div
          role="tablist"
          aria-label="Inspector sections"
          className="flex h-full min-w-0 flex-1 items-stretch gap-0.5"
        >
          {PRIMARY_TABS.map((t) => {
            const active = rightTab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={(e) => {
                  setRightTab(t.id);
                  setMoreTabsOpen(false);
                  e.currentTarget.blur();
                }}
                className={cn(
                  "inline-flex items-center border-b-2 px-2 text-[11.5px] transition-colors cursor-pointer",
                  active
                    ? "border-[var(--accent)] font-semibold text-[var(--accent)]"
                    : "border-transparent font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {t.label}
              </button>
            );
          })}

          <div className="relative flex items-stretch">
            <button
              type="button"
              onClick={() => setMoreTabsOpen((v) => !v)}
              aria-expanded={moreTabsOpen}
              title="Agents, Workflow, Logs"
              className={cn(
                "inline-flex items-center gap-1 border-b-2 px-2 text-[11.5px] transition-colors cursor-pointer",
                activeSecondary
                  ? "border-[var(--accent)] font-semibold text-[var(--accent)]"
                  : "border-transparent font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              )}
            >
              <span>{activeSecondary ? activeSecondary.label : "More"}</span>
              <MoreHorizontal className="h-3 w-3" />
            </button>
            {moreTabsOpen && (
              <div className="swiss-popover absolute right-0 top-[calc(100%+2px)] z-40 w-36 p-1">
                {SECONDARY_TABS.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => {
                      setRightTab(t.id);
                      setMoreTabsOpen(false);
                    }}
                    className={cn(
                      "flex w-full items-center justify-between px-2.5 py-1.5 text-left text-[12px] cursor-pointer",
                      rightTab === t.id
                        ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                        : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    )}
                  >
                    <span>{t.label}</span>
                    {rightTab === t.id && <Check className="h-3 w-3" />}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>

        <button
          type="button"
          onClick={toggleRightCollapsed}
          title={isDrawer ? "Close inspector" : "Collapse panel (Ctrl+I)"}
          aria-label="Collapse panel"
          className="btn-tertiary btn-icon shrink-0"
        >
          {isDrawer ? <X className="h-4 w-4" /> : <PanelRightClose className="h-4 w-4" />}
        </button>
      </div>

      {/* Body */}
      <div className="flex flex-1 flex-col overflow-y-auto p-3.5">
        {rightTab === "code" && (
          <div className="flex min-h-0 flex-1 flex-col gap-2">
            <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
              <div className="min-w-0">
                <div className="truncate font-mono text-[11.5px] font-semibold text-[var(--text-primary)]">
                  {selectedFile?.path || activePreviewFile || "No file open"}
                </div>
                {editorDirty && (
                  <div className="font-mono text-[10px] text-[var(--warning)]">Unsaved changes</div>
                )}
              </div>
              {selectedFile && (
                <button
                  type="button"
                  disabled={!editorDirty || editorSaving}
                  onClick={() => void handleSaveEditorFile()}
                  className="btn-primary btn-sm shrink-0 gap-1"
                >
                  <Save className="h-3 w-3" />
                  <span>{editorSaving ? "Saving…" : "Save"}</span>
                </button>
              )}
            </div>

            {!activeProjectId ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-10 text-center text-[12px] text-[var(--text-secondary)]">
                Select a project in the sidebar and click any file to preview or edit it here.
              </div>
            ) : editorLoading ? (
              <div className="flex items-center gap-2 py-8 text-[12px] text-[var(--text-secondary)]">
                <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" /> Loading file…
              </div>
            ) : editorError ? (
              <div className="border border-[var(--error)]/40 bg-[var(--error)]/10 p-2.5 text-[11.5px] text-[var(--error)]">
                {editorError}
              </div>
            ) : !selectedFile ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-10 text-center text-[12px] text-[var(--text-secondary)]">
                Click a file in the sidebar tree or a file reference in chat to open it.
              </div>
            ) : (
              <textarea
                value={editorDraft}
                onChange={(e) => {
                  setEditorDraft(e.target.value);
                  setEditorDirty(e.target.value !== selectedFile.content);
                }}
                spellCheck={false}
                className="min-h-[360px] w-full flex-1 resize-none border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 font-mono text-[11.5px] leading-[1.6] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            )}
          </div>
        )}

        {rightTab === "timeline" && (
          <div className="flex flex-1 flex-col">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-[13px] font-semibold tracking-[-0.01em] text-[var(--text-primary)]">
                Live Execution Timeline
              </span>
              <span className="inline-flex items-center gap-1.5 font-mono text-[11px] text-[var(--text-secondary)]">
                <span className="h-2 w-2 rounded-[var(--radius-sm)] bg-[var(--success)]" />
                {timelineItems.length} events
              </span>
            </div>

            {timelineItems.length === 0 ? (
              <div className="flex flex-1 flex-col items-center justify-center px-4 py-12 text-center">
                <Sparkles className="mb-3 h-7 w-7 text-[var(--text-primary)]/75" />
                <div className="text-[14px] font-semibold text-[var(--text-primary)]">
                  No execution yet
                </div>
                <div className="mt-1 max-w-[24ch] text-[12px] leading-relaxed text-[var(--text-secondary)]">
                  Start your agent to see the timeline
                </div>
              </div>
            ) : (
              <div className="space-y-2">
                {timelineItems.map((item) => {
                  const isOpen = expandedTimelineId === item.id;
                  return (
                    <div
                      key={item.id}
                      className="overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)]"
                    >
                      <button
                        type="button"
                        onClick={() => setExpandedTimelineId(isOpen ? null : item.id)}
                        className="flex w-full items-center gap-2.5 px-3 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer"
                      >
                        {item.status === "running" ? (
                          <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent)]" />
                        ) : item.status === "error" ? (
                          <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[var(--error)]" />
                        ) : item.status === "pending" ? (
                          <Shield className="h-3.5 w-3.5 shrink-0 text-[var(--warning)]" />
                        ) : (
                          <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[var(--success)]" />
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate font-mono text-[11.5px] font-semibold text-[var(--text-primary)]">
                            {item.title}
                          </div>
                          <div className="truncate text-[11px] text-[var(--text-secondary)]">
                            {item.subtitle}
                          </div>
                        </div>
                        {item.detail &&
                          (isOpen ? (
                            <ChevronDown className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                          ) : (
                            <ChevronRight className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                          ))}
                      </button>
                      {isOpen && item.detail && (
                        <pre className="max-h-56 overflow-auto border-t border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] p-2.5 font-mono text-[10.5px] text-[var(--text-primary)] whitespace-pre-wrap break-words">
                          {item.detail}
                        </pre>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {rightTab === "agents" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                Live Swarm Agents ({agents?.agents.length ?? 0})
              </span>
              <button
                type="button"
                onClick={() => setWorkspaceMode("swarm")}
                className="font-mono text-[10.5px] font-medium text-[var(--accent)] hover:underline cursor-pointer"
              >
                Full View →
              </button>
            </div>
            {(agents?.agents ?? []).length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No active swarm workers. Open <strong>Multi-Agent</strong> mode to spawn or coordinate
                workers.
              </div>
            ) : (
              <div className="space-y-2">
                {(agents?.agents ?? []).map((a) => (
                  <div
                    key={a.id}
                    className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] p-2.5"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex min-w-0 items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
                        <Bot className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                        <span className="truncate">{a.label || a.id.slice(0, 10)}</span>
                      </span>
                      <span className="rounded-[var(--radius-sm)] bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
                        {a.role}
                      </span>
                    </div>
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--text-secondary)]">
                      {a.status} · {a.provider || "daemon"}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {rightTab === "workflow" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                Workflow Tasks ({(agents?.tasks.length ?? 0) + todosList.length})
              </span>
              <button
                type="button"
                onClick={() => setWorkspaceMode("workflow")}
                className="font-mono text-[10.5px] font-medium text-[var(--accent)] hover:underline cursor-pointer"
              >
                DAG Canvas →
              </button>
            </div>

            {todosList.length === 0 && (agents?.tasks.length ?? 0) === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No active DAG tasks yet. Switch to <strong>Workflow</strong> mode to launch a plan or
                inspect dependencies.
              </div>
            ) : (
              <div className="space-y-1.5">
                {todosList.map((td, idx) => (
                  <div
                    key={`td-${idx}`}
                    className="flex items-start gap-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-2.5 py-2 text-[11.5px]"
                  >
                    <Check
                      className={cn(
                        "mt-0.5 h-3.5 w-3.5 shrink-0",
                        td.status === "completed" || td.done
                          ? "text-[var(--success)]"
                          : "text-[var(--text-secondary)]/45"
                      )}
                    />
                    <span className="text-[var(--text-primary)]">
                      {String(td.content ?? td.title ?? td.text ?? "Task")}
                    </span>
                  </div>
                ))}
                {(agents?.tasks ?? []).map((t) => (
                  <div
                    key={t.id}
                    className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-2.5 py-2"
                  >
                    <div className="flex items-center gap-1.5 text-[11.5px] font-semibold text-[var(--text-primary)]">
                      <GitBranch className="h-3 w-3 text-[var(--accent)]" />
                      <span className="truncate">{t.content}</span>
                    </div>
                    <div className="mt-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                      {t.status}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {rightTab === "diffs" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <div>
                <div className="text-[13px] font-semibold text-[var(--text-primary)]">
                  {gitSnap?.branch ? `Git · ${gitSnap.branch}` : "Workspace Diffs"}
                </div>
                {(diffStats.additions > 0 || diffStats.deletions > 0) && (
                  <div className="mt-0.5 flex items-center gap-2 font-mono text-[10.5px]">
                    <span className="text-[var(--success)]">+{diffStats.additions}</span>
                    <span className="text-[var(--error)]">-{diffStats.deletions}</span>
                  </div>
                )}
              </div>
              <button
                type="button"
                onClick={() => void loadGitAndFiles()}
                className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--accent)] cursor-pointer"
              >
                <RefreshCw className={cn("h-3 w-3", gitLoading && "animate-spin")} /> Refresh
              </button>
            </div>

            {!activeProjectId && (
              <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                Select a workspace folder in the sidebar to review changed files and diffs.
              </div>
            )}

            {gitError && (
              <div className="rounded-[var(--radius-sm)] border border-[var(--error)]/40 bg-[var(--error)]/10 p-2.5 text-[11.5px] text-[var(--error)]">
                {gitError}
              </div>
            )}

            {gitSnap && (
              <>
                {gitSnap.files.length > 0 && (
                  <div className="space-y-1">
                    {gitSnap.files.slice(0, 20).map((f) => (
                      <div
                        key={f.path}
                        className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-2.5 py-1.5 text-[11.5px]"
                      >
                        <button
                          type="button"
                          onClick={() => openFileInEditor(f.path)}
                          className="min-w-0 flex-1 truncate text-left font-mono text-[var(--text-primary)] hover:text-[var(--accent)] cursor-pointer"
                        >
                          {f.path}
                        </button>
                        <button
                          type="button"
                          title="Revert file"
                          onClick={async () => {
                            if (!activeProjectId) return;
                            try {
                              const msg = await alphaIpc.gitRevertFile(activeProjectId, f.path);
                              pushToast({ tone: "success", title: "Reverted", description: msg });
                              await loadGitAndFiles();
                            } catch (err) {
                              pushToast({ tone: "error", title: "Revert failed", description: String(err) });
                            }
                          }}
                          className="shrink-0 p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                        >
                          <RotateCcw className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          onClick={async () => {
                            if (!activeProjectId) return;
                            await alphaIpc.gitStageFiles(activeProjectId, [f.path], f.staged);
                            await loadGitAndFiles();
                          }}
                          className="shrink-0 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2 py-0.5 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                        >
                          {f.staged ? "Unstage" : "Stage"}
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                <DiffLines diff={gitSnap.diff} />

                <div className="flex gap-1.5">
                  <input
                    value={commitMsg}
                    onChange={(e) => setCommitMsg(e.target.value)}
                    placeholder="Commit message…"
                    className="h-8.5 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-3 text-[12px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                  />
                  <button
                    type="button"
                    disabled={!commitMsg.trim()}
                    onClick={() => void handleCommit()}
                    className="btn-primary inline-flex h-8.5 items-center gap-1 rounded-[var(--radius-sm)] px-3 text-[11.5px] font-semibold cursor-pointer disabled:cursor-not-allowed"
                  >
                    <GitCommitHorizontal className="h-3.5 w-3.5" />
                    Commit
                  </button>
                </div>
              </>
            )}

            {selectedFile && (
              <div className="overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)]">
                <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5">
                  <span className="truncate font-mono text-[11px] font-medium text-[var(--accent)]">
                    {selectedFile.path}
                  </span>
                  <button
                    type="button"
                    onClick={() => setSelectedFile(null)}
                    className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>
                <pre className="max-h-60 overflow-auto p-2.5 font-mono text-[10.5px] leading-[1.5]">
                  {selectedFile.content.slice(0, 8000)}
                </pre>
              </div>
            )}
          </div>
        )}

        {rightTab === "permissions" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                Security & Access
              </span>
              {isTauriRuntime() && (
                <button
                  type="button"
                  onClick={() => void alphaIpc.visionEmbeddedAction("emergency_stop", "User stop")}
                  className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] bg-[var(--error)] px-2.5 py-1 text-[10.5px] font-semibold text-white cursor-pointer"
                >
                  <OctagonAlert className="h-3 w-3" /> E-Stop
                </button>
              )}
            </div>

            <div className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2.5 text-[12px] text-[var(--text-secondary)]">
              Full Control is active for this desktop workspace. Immutable baseline safety guards (sensitive secrets, `.git/*`, `.aws/*`, destructive wipes, and workspace boundaries) remain enforced in the backend.
            </div>

            {isTauriRuntime() && (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] p-2.5 space-y-1.5">
                <div className="type-eyebrow">Desktop Control Policy</div>
                <div className="flex gap-1">
                  {(["read_only", "approval_required", "trusted"] as const).map((prof) => (
                    <button
                      key={prof}
                      type="button"
                      onClick={async () => {
                        await alphaIpc.visionEmbeddedSetProfile(prof);
                        pushToast({ tone: "success", title: `Vision policy: ${prof}` });
                      }}
                      className="btn-secondary flex-1 rounded-[var(--radius-sm)] py-1 font-mono text-[9.5px] text-[var(--text-primary)] hover:border-[var(--accent)] cursor-pointer"
                    >
                      {prof.replace("_", " ")}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {daemon.pendingStdin && (
              <div className="space-y-2 rounded-[var(--radius-md)] border border-[var(--warning)]/50 bg-[var(--glass-bg-elevated)] p-3">
                <div className="text-[12px] font-semibold text-[var(--text-primary)]">
                  Pending Engine Approval
                </div>
                <div className="text-[11.5px] text-[var(--text-secondary)]">
                  {daemon.pendingStdin.prompt || "Waiting for confirmation"}
                </div>
                <div className="flex gap-1.5">
                  <input
                    value={stdinReply}
                    onChange={(e) => setStdinReply(e.target.value)}
                    placeholder="y / n / response"
                    className="h-8 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--glass-bg-card)] px-3 text-[12px] outline-none focus:border-[var(--accent)]"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      void daemon.submitStdin(stdinReply || "y");
                      setStdinReply("");
                    }}
                    className="btn-primary rounded-[var(--radius-sm)] px-3 text-[11.5px] font-semibold cursor-pointer"
                  >
                    Send
                  </button>
                </div>
              </div>
            )}

            {vision?.pending_approval && (
              <div className="space-y-2 rounded-[var(--radius-md)] border border-[var(--accent-border)] bg-[var(--accent-soft)] p-3">
                <div className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
                  <ShieldCheck className="h-4 w-4 text-[var(--accent)]" />
                  Alpha Vision Approval
                </div>
                <div className="text-[11.5px] text-[var(--text-secondary)]">
                  {vision.pending_approval.action_summary ||
                    vision.pending_approval.reason ||
                    "Confirm desktop action"}
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={async () => {
                      await alphaIpc.visionConfirm(vision.pending_approval!.ticket_id, true);
                      await refreshVision();
                    }}
                    className="btn-primary flex-1 rounded-[var(--radius-sm)] py-1.5 text-[11.5px] font-semibold cursor-pointer"
                  >
                    Approve
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      await alphaIpc.visionConfirm(vision.pending_approval!.ticket_id, false);
                      await refreshVision();
                    }}
                    className="btn-secondary flex-1 rounded-[var(--radius-sm)] py-1.5 text-[11.5px] font-medium text-[var(--text-primary)] cursor-pointer"
                  >
                    Deny
                  </button>
                </div>
              </div>
            )}

            {daemon.snapshot?.mcp_status && (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] p-2.5">
                <div className="type-eyebrow mb-1">Live MCP Diagnostics</div>
                <pre className="max-h-28 overflow-auto font-mono text-[10px] text-[var(--text-secondary)]">
                  {JSON.stringify(daemon.snapshot.mcp_status, null, 2)}
                </pre>
              </div>
            )}

            <div>
              <div className="mb-2 flex items-center justify-between">
                <span className="type-eyebrow">Tool Access ({daemon.tools.length})</span>
                {daemon.activeDaemonSessionId && (
                  <button
                    type="button"
                    onClick={() => void daemon.refreshTools()}
                    className="font-mono text-[10.5px] font-medium text-[var(--accent)] cursor-pointer"
                  >
                    Reload
                  </button>
                )}
              </div>
              {daemon.tools.length === 0 ? (
                <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border-subtle)] px-3 py-6 text-center text-[11.5px] text-[var(--text-secondary)]">
                  Attach to the Alpha TUI engine to inspect and toggle tool permissions.
                </div>
              ) : (
                <div className="space-y-1.5">
                  {daemon.tools.map((tool, i) => {
                    const name = String(tool.name ?? `tool-${i}`);
                    const disabled = daemon.disabledTools.includes(name);
                    return (
                      <div
                        key={name}
                        className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-2.5 py-2"
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <Wrench className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                          <span className="truncate font-mono text-[11px] font-medium text-[var(--text-primary)]">
                            {name}
                          </span>
                        </div>
                        <button
                          type="button"
                          onClick={() => void daemon.toggleTool(name, disabled)}
                          className={cn(
                            "rounded-[var(--radius-sm)] px-2.5 py-0.5 font-mono text-[10px] font-semibold cursor-pointer",
                            disabled
                              ? "bg-[var(--bg-active)] text-[var(--text-secondary)]"
                              : "bg-[var(--success)]/18 text-[var(--success)]"
                          )}
                        >
                          {disabled ? "Blocked" : "Allowed"}
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        )}

        {rightTab === "tools" && (
          <div className="space-y-3.5">
            <div className="text-[13px] font-semibold text-[var(--text-primary)]">
              Session Context & Memory
            </div>

            <div className="space-y-1.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] p-3 text-[12px]">
              <div className="flex justify-between gap-2">
                <span className="text-[var(--text-secondary)]">Engine</span>
                <span className="font-mono font-medium text-[var(--text-primary)]">
                  {daemon.activeDaemonSessionId ? "alpha serve (shared)" : "standby"}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-[var(--text-secondary)]">Model</span>
                <span className="max-w-[170px] truncate font-mono font-medium text-[var(--text-primary)]">
                  {daemon.snapshot?.model || "default"}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-[var(--text-secondary)]">Compaction</span>
                <span className="font-mono font-medium text-[var(--text-primary)]">
                  {daemon.snapshot?.compaction_mode || "auto"}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-[var(--text-secondary)]">Memory Feature</span>
                <span className="font-mono font-medium text-[var(--text-primary)]">
                  {daemon.snapshot?.memory_enabled ? "enabled" : "off / standby"}
                </span>
              </div>
            </div>

            {daemon.activeDaemonSessionId && (
              <div className="flex gap-1.5">
                <button
                  type="button"
                  onClick={async () => {
                    await alphaIpc.daemonTriggerMemoryExtraction(daemon.activeDaemonSessionId!);
                    pushToast({ tone: "success", title: "Triggered memory extraction" });
                  }}
                  className="btn-secondary inline-flex flex-1 items-center justify-center gap-1.5 rounded-[var(--radius-sm)] py-1.5 text-[11px] font-medium cursor-pointer"
                >
                  <Brain className="h-3.5 w-3.5 text-[var(--accent)]" /> Extract Memory
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await alphaIpc.daemonReloadServer(daemon.activeDaemonSessionId!);
                    pushToast({ tone: "success", title: "Reloaded Alpha daemon" });
                  }}
                  className="btn-secondary inline-flex items-center justify-center gap-1 rounded-[var(--radius-sm)] px-3 py-1.5 text-[11px] font-medium cursor-pointer"
                >
                  <RefreshCw className="h-3 w-3" /> Reload
                </button>
              </div>
            )}

            {files.length > 0 && (
              <div>
                <div className="type-eyebrow mb-1.5">Workspace Files</div>
                <div className="space-y-0.5">
                  {files.slice(0, 18).map((entry) => (
                    <button
                      key={entry.path}
                      type="button"
                      disabled={entry.is_dir}
                      onClick={() => !entry.is_dir && void handleOpenFile(entry.path)}
                      className="flex w-full items-center gap-2 rounded-[8px] px-2 py-1 text-left font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-70 cursor-pointer"
                    >
                      <FileCode2 className="h-3.5 w-3.5 shrink-0" />
                      <span className="truncate">{entry.name}</span>
                    </button>
                  ))}
                </div>
              </div>
            )}

            {swarmList.length > 0 && (
              <div>
                <div className="type-eyebrow mb-1.5">Swarm Members</div>
                <div className="space-y-1">
                  {swarmList.map((m, idx) => (
                    <div
                      key={idx}
                      className="rounded-[8px] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)]"
                    >
                      {String(m.label ?? m.name ?? m.session_id ?? `agent-${idx}`)}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        {rightTab === "logs" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="flex items-center gap-1.5 text-[13px] font-semibold text-[var(--text-primary)]">
                <ScrollText className="h-4 w-4 text-[var(--accent)]" />
                Logs & Diagnostics
              </span>
              {activity.length > 0 && (
                <button
                  type="button"
                  onClick={() => void clearAllActivity()}
                  className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                >
                  <Trash2 className="h-3 w-3" /> Clear
                </button>
              )}
            </div>

            {overview && (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] p-2.5 font-mono text-[10.5px] space-y-1">
                <div className="flex justify-between">
                  <span className="text-[var(--text-secondary)]">Runtime</span>
                  <span className="text-[var(--text-primary)]">
                    {overview.platform_os} / {overview.platform_arch}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-[var(--text-secondary)]">Daemons</span>
                  <span className="text-[var(--text-primary)]">{overview.active_daemon_count}</span>
                </div>
                {overview.total_memory_gb != null && (
                  <div className="flex justify-between">
                    <span className="text-[var(--text-secondary)]">RAM Free</span>
                    <span className="text-[var(--text-primary)]">
                      {overview.available_memory_gb?.toFixed(1) ?? "?"} /{" "}
                      {overview.total_memory_gb.toFixed(1)} GB
                    </span>
                  </div>
                )}
              </div>
            )}

            {activity.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No runtime activity logs recorded yet.
              </div>
            ) : (
              <div className="space-y-1.5">
                {activity.slice(0, 40).map((ev) => (
                  <div
                    key={ev.id}
                    className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-card)] px-2.5 py-2 text-[11px]"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate font-semibold text-[var(--text-primary)]">
                        {ev.title}
                      </span>
                      <span className="shrink-0 font-mono text-[9.5px] text-[var(--text-secondary)]">
                        {ev.event_type}
                      </span>
                    </div>
                    {ev.detail && (
                      <div className="mt-0.5 line-clamp-2 text-[var(--text-secondary)]">
                        {ev.detail}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </aside>
  );
}
