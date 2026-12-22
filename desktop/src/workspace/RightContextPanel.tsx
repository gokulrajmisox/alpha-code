import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Bot,
  Brain,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Eye,
  FileCode2,
  FilePlus2,
  Folder,
  GitBranch,
  GitCommitHorizontal,
  Loader2,
  MoreHorizontal,
  OctagonAlert,
  PanelRightClose,
  Play,
  RefreshCw,
  RotateCcw,
  Save,
  ScrollText,
  Search,
  Shield,
  ShieldCheck,
  Sparkles,
  Terminal as TerminalIcon,
  Trash2,
  Wrench,
  X,
} from "lucide-react";
import { CodeBlock } from "../components/chat/CodeBlock";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout, type RightPanelTab } from "../lib/layout-store";
import type {
  ConversationFileChange,
  ConversationMemory,
  FileEntry,
  GitDiffSnapshot,
  WorkspaceFileEntry,
} from "../lib/types";
import { cn } from "../lib/utils";

const PRIMARY_TABS: { id: RightPanelTab; label: string }[] = [
  { id: "files", label: "Files" },
  { id: "code", label: "Code" },
  { id: "diffs", label: "Diff" },
  { id: "preview", label: "Preview" },
  { id: "terminal", label: "Terminal" },
];

const SECONDARY_TABS: { id: RightPanelTab; label: string }[] = [
  { id: "memory", label: "Memory" },
  { id: "timeline", label: "Task" },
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

function inferLang(pathOrTitle: string): string {
  const ext = pathOrTitle.split(".").pop()?.toLowerCase() ?? "";
  if (ext === "ts" || ext === "tsx") return ext;
  if (ext === "js" || ext === "jsx" || ext === "mjs" || ext === "cjs") return "js";
  if (ext === "rs") return "rust";
  if (ext === "py") return "python";
  if (ext === "html" || ext === "htm" || ext === "svg") return "html";
  if (ext === "css" || ext === "scss") return "css";
  if (ext === "json") return "json";
  if (ext === "toml" || ext === "yaml" || ext === "yml") return ext;
  if (ext === "sh" || ext === "ps1") return "bash";
  if (ext === "sql") return "sql";
  return "text";
}

function DiffLines({ diff }: { diff: string }) {
  if (!diff.trim()) {
    return (
      <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
        No changes to display.
      </div>
    );
  }
  const lines = diff.split("\n");
  return (
    <pre className="max-h-80 overflow-auto border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2 font-mono text-[10.5px] leading-[1.55]">
      {lines.map((line, i) => {
        const isAdd = line.startsWith("+") && !line.startsWith("+++");
        const isDel = line.startsWith("-") && !line.startsWith("---");
        const isHunk = line.startsWith("@@") || line.startsWith("diff --git") || line.startsWith("---") || line.startsWith("+++");
        return (
          <div
            key={i}
            className={cn(
              "whitespace-pre px-1.5",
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

interface TermEntry {
  id: number;
  command: string;
  stdout: string;
  stderr: string;
  exitCode: number | null;
  ok: boolean;
  durationMs: number;
}

export function RightContextPanel({ isDrawer = false }: RightContextPanelProps) {
  const {
    activeProjectId,
    activeConversationId,
    activeExecution,
    executionEvents,
    agents,
    activity,
    clearAllActivity,
    overview,
    vision,
    refreshVision,
    askConfirm,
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
    activeSnippet,
    clearActiveSnippet,
    openFileInEditor,
  } = useLayout();

  const chatKey = daemon.activeDaemonSessionId || activeConversationId || "";

  // File explorer scope
  const [filesScope, setFilesScope] = useState<"chat" | "project">("chat");
  const [chatFiles, setChatFiles] = useState<WorkspaceFileEntry[]>([]);
  const [projectFiles, setProjectFiles] = useState<FileEntry[]>([]);
  const [newFileName, setNewFileName] = useState("");
  const [creatingFile, setCreatingFile] = useState(false);

  // Code editor state
  const [editorSource, setEditorSource] = useState<"chat" | "project" | "snippet">("project");
  const [selectedFile, setSelectedFile] = useState<{ path: string; content: string } | null>(null);
  const [editorDraft, setEditorDraft] = useState("");
  const [editorDirty, setEditorDirty] = useState(false);
  const [editorSaving, setEditorSaving] = useState(false);
  const [editorError, setEditorError] = useState<string | null>(null);
  const [editorLoading, setEditorLoading] = useState(false);
  const [editorViewMode, setEditorViewMode] = useState<"edit" | "syntax">("edit");
  const [editorSearchOpen, setEditorSearchOpen] = useState(false);
  const [editorSearch, setEditorSearch] = useState("");
  const [snippetSavePath, setSnippetSavePath] = useState("");
  const gutterRef = useRef<HTMLDivElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  // Diff state
  const [diffScope, setDiffScope] = useState<"chat" | "repo">("chat");
  const [chatChanges, setChatChanges] = useState<ConversationFileChange[]>([]);
  const [selectedChatDiffFile, setSelectedChatDiffFile] = useState<string | null>(null);
  const [chatDiffText, setChatDiffText] = useState("");
  const [gitSnap, setGitSnap] = useState<GitDiffSnapshot | null>(null);
  const [gitLoading, setGitLoading] = useState(false);
  const [gitError, setGitError] = useState<string | null>(null);
  const [commitMsg, setCommitMsg] = useState("");

  // Preview state
  const [previewUrl, setPreviewUrl] = useState("");
  const [activePreviewUrl, setActivePreviewUrl] = useState<string | null>(null);

  // Terminal state
  const [termCmd, setTermCmd] = useState("");
  const [termBusy, setTermBusy] = useState(false);
  const [termHistory, setTermHistory] = useState<TermEntry[]>([]);

  // Memory state
  const [memory, setMemory] = useState<ConversationMemory | null>(null);
  const [memNoteKind, setMemNoteKind] = useState<"decisions" | "constraints" | "instructions" | "tasks">("decisions");
  const [memNoteText, setMemNoteText] = useState("");
  const [memSummaryDraft, setMemSummaryDraft] = useState("");
  const [memArchDraft, setMemArchDraft] = useState("");
  const [memLoading, setMemLoading] = useState(false);

  const [expandedTimelineId, setExpandedTimelineId] = useState<string | null>(null);
  const [stdinReply, setStdinReply] = useState("");
  const [moreTabsOpen, setMoreTabsOpen] = useState(false);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!moreTabsOpen) return;
    const onDown = (e: MouseEvent) => {
      if (moreMenuRef.current && !moreMenuRef.current.contains(e.target as Node)) {
        setMoreTabsOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMoreTabsOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [moreTabsOpen]);

  const loadFiles = useCallback(async () => {
    if (!isTauriRuntime()) {
      setChatFiles([]);
      setProjectFiles([]);
      return;
    }
    if (chatKey) {
      await alphaIpc.cwEnsureWorkspace(chatKey, "New Conversation", null).catch(() => null);
      const cf = await alphaIpc.cwListFiles(chatKey, "").catch(() => []);
      setChatFiles(cf);
    } else {
      setChatFiles([]);
    }
    if (activeProjectId) {
      const pf = await alphaIpc.listWorkspaceDir(activeProjectId, "").catch(() => []);
      setProjectFiles(pf.slice(0, 80));
    } else {
      setProjectFiles([]);
    }
  }, [chatKey, activeProjectId]);

  const loadGitAndChanges = useCallback(
    async (targetPath?: string | null) => {
      if (!isTauriRuntime()) return;
      setGitLoading(true);
      setGitError(null);
      try {
        if (chatKey) {
          const ch = await alphaIpc.cwGetFileChanges(chatKey).catch(() => []);
          setChatChanges(ch);
          const pick = targetPath ?? selectedChatDiffFile ?? ch[0]?.path ?? null;
          if (pick) {
            setSelectedChatDiffFile(pick);
            const dt = await alphaIpc.cwDiffFile(chatKey, pick).catch(() => "");
            setChatDiffText(dt);
          } else {
            setChatDiffText("");
          }
        } else {
          setChatChanges([]);
          setChatDiffText("");
        }
        if (activeProjectId) {
          const diff = await alphaIpc
            .getWorkspaceGitDiff(activeProjectId, targetPath ?? activeDiffFile ?? null, false)
            .catch((e) => {
              setGitError(String(e));
              return null;
            });
          setGitSnap(diff);
        } else {
          setGitSnap(null);
        }
      } finally {
        setGitLoading(false);
      }
    },
    [chatKey, activeProjectId, activeDiffFile, selectedChatDiffFile]
  );

  const loadMemory = useCallback(async () => {
    if (!isTauriRuntime() || !chatKey) {
      setMemory(null);
      return;
    }
    setMemLoading(true);
    try {
      const m = await alphaIpc.cwGetMemory(chatKey).catch(() => null);
      setMemory(m);
      setMemSummaryDraft(m?.summary ?? "");
      setMemArchDraft(m?.architecture ?? "");
    } finally {
      setMemLoading(false);
    }
  }, [chatKey]);

  // React to snippet opened from chat code reference card.
  useEffect(() => {
    if (!activeSnippet) return;
    setEditorSource("snippet");
    setSelectedFile({ path: activeSnippet.title, content: activeSnippet.content });
    setEditorDraft(activeSnippet.content);
    setSnippetSavePath(activeSnippet.title);
    setEditorDirty(false);
    setEditorError(null);
    setEditorLoading(false);
  }, [activeSnippet]);

  // Load real file content when clicking a file in sidebar tree, Files tab, or chat link.
  useEffect(() => {
    if (activeSnippet || !activePreviewFile || !isTauriRuntime()) return;
    let alive = true;
    setEditorLoading(true);
    setEditorError(null);

    const tryLoad = async () => {
      if (filesScope === "chat" && chatKey) {
        try {
          const content = await alphaIpc.cwReadFile(chatKey, activePreviewFile);
          if (!alive) return;
          setEditorSource("chat");
          setSelectedFile({ path: activePreviewFile, content });
          setEditorDraft(content);
          setEditorDirty(false);
          return;
        } catch {
          // Fall through to project workspace if file lives in linked repo.
        }
      }
      if (activeProjectId) {
        const res = await alphaIpc.readWorkspaceFile(activeProjectId, activePreviewFile);
        if (!alive) return;
        setEditorSource("project");
        setSelectedFile({ path: activePreviewFile, content: res.content });
        setEditorDraft(res.content);
        setEditorDirty(false);
      } else if (chatKey) {
        const content = await alphaIpc.cwReadFile(chatKey, activePreviewFile);
        if (!alive) return;
        setEditorSource("chat");
        setSelectedFile({ path: activePreviewFile, content });
        setEditorDraft(content);
        setEditorDirty(false);
      } else {
        throw new Error("No active chat workspace or project folder selected.");
      }
    };

    void tryLoad()
      .catch((err) => {
        if (alive) setEditorError(String(err));
      })
      .finally(() => {
        if (alive) setEditorLoading(false);
      });

    return () => {
      alive = false;
    };
  }, [activePreviewFile, activeProjectId, chatKey, filesScope, activeSnippet]);

  useEffect(() => {
    if (rightTab === "files") {
      void loadFiles();
    } else if (rightTab === "diffs" || rightTab === "tools") {
      void loadGitAndChanges(activeDiffFile || null);
    } else if (rightTab === "memory") {
      void loadMemory();
    }
  }, [rightTab, activeDiffFile, loadFiles, loadGitAndChanges, loadMemory]);

  const handleSaveEditorFile = useCallback(async () => {
    if (!selectedFile || !isTauriRuntime()) return;
    setEditorSaving(true);
    try {
      if (editorSource === "snippet") {
        if (!chatKey) {
          pushToast({ tone: "error", title: "Start or select a chat first to save snippets." });
          return;
        }
        const target = snippetSavePath.trim() || selectedFile.path;
        await alphaIpc.cwEnsureWorkspace(chatKey, "New Conversation", null);
        await alphaIpc.cwWriteFile(chatKey, target, editorDraft);
        clearActiveSnippet();
        setEditorSource("chat");
        setSelectedFile({ path: target, content: editorDraft });
        setEditorDirty(false);
        pushToast({ tone: "success", title: `Saved ${target} to chat workspace` });
        void loadFiles();
        void loadGitAndChanges(target);
      } else if (editorSource === "chat") {
        if (!chatKey) return;
        await alphaIpc.cwWriteFile(chatKey, selectedFile.path, editorDraft);
        setSelectedFile({ path: selectedFile.path, content: editorDraft });
        setEditorDirty(false);
        pushToast({ tone: "success", title: `Saved ${selectedFile.path}` });
        void loadGitAndChanges(selectedFile.path);
      } else {
        if (!activeProjectId) return;
        await alphaIpc.writeWorkspaceFile(activeProjectId, selectedFile.path, editorDraft);
        setSelectedFile({ path: selectedFile.path, content: editorDraft });
        setEditorDirty(false);
        pushToast({ tone: "success", title: `Saved ${selectedFile.path}` });
        void loadGitAndChanges();
      }
    } catch (err) {
      pushToast({ tone: "error", title: "Save failed", description: String(err) });
    } finally {
      setEditorSaving(false);
    }
  }, [
    selectedFile,
    editorSource,
    chatKey,
    snippetSavePath,
    editorDraft,
    activeProjectId,
    clearActiveSnippet,
    pushToast,
    loadFiles,
    loadGitAndChanges,
  ]);

  const handleCreateChatFile = async () => {
    const clean = newFileName.trim();
    if (!clean || !chatKey || !isTauriRuntime()) return;
    try {
      await alphaIpc.cwEnsureWorkspace(chatKey, "New Conversation", null);
      await alphaIpc.cwWriteFile(chatKey, clean, "");
      setNewFileName("");
      setCreatingFile(false);
      setFilesScope("chat");
      await loadFiles();
      openFileInEditor(clean);
    } catch (err) {
      pushToast({ tone: "error", title: "Could not create file", description: String(err) });
    }
  };

  const handleCommit = async () => {
    if (!activeProjectId || !commitMsg.trim()) return;
    try {
      await alphaIpc.gitCommitChanges(activeProjectId, commitMsg.trim());
      setCommitMsg("");
      pushToast({ tone: "success", title: "Committed changes" });
      await loadGitAndChanges();
    } catch (err) {
      pushToast({ tone: "error", title: "Commit failed", description: String(err) });
    }
  };

  const handleRunTerminal = async () => {
    const cmd = termCmd.trim();
    if (!cmd || !activeProjectId || !isTauriRuntime()) return;
    setTermBusy(true);
    const t0 = Date.now();
    try {
      const res = await alphaIpc.runWorkspaceCommand(activeProjectId, cmd);
      setTermHistory((prev) => [
        {
          id: Date.now(),
          command: cmd,
          stdout: res.stdout || "",
          stderr: res.stderr || "",
          exitCode: res.exit_code ?? null,
          ok: res.passed,
          durationMs: Date.now() - t0,
        },
        ...prev,
      ].slice(0, 30));
      setTermCmd("");
    } catch (err) {
      setTermHistory((prev) => [
        {
          id: Date.now(),
          command: cmd,
          stdout: "",
          stderr: String(err),
          exitCode: -1,
          ok: false,
          durationMs: Date.now() - t0,
        },
        ...prev,
      ].slice(0, 30));
    } finally {
      setTermBusy(false);
    }
  };

  const handleAddMemoryNote = async () => {
    if (!memNoteText.trim() || !chatKey || !isTauriRuntime()) return;
    const existing = memory?.[memNoteKind] ?? [];
    const updated = await alphaIpc
      .cwUpdateMemory(chatKey, { [memNoteKind]: [...existing, memNoteText.trim()] })
      .catch(() => null);
    if (updated) {
      setMemory(updated);
      setMemNoteText("");
      pushToast({ tone: "success", title: "Added to chat memory" });
    }
  };

  const handleSaveMemoryText = async () => {
    if (!chatKey || !isTauriRuntime()) return;
    const updated = await alphaIpc
      .cwUpdateMemory(chatKey, { summary: memSummaryDraft, architecture: memArchDraft })
      .catch(() => null);
    if (updated) {
      setMemory(updated);
      pushToast({ tone: "success", title: "Saved chat memory" });
    }
  };

  const handleClearMemory = () => {
    if (!chatKey) return;
    askConfirm({
      title: "Clear this chat's memory?",
      description: "Resets only this conversation's isolated memory.json. Other chats are untouched.",
      confirmLabel: "Clear memory",
      danger: true,
      onConfirm: async () => {
        const cleared = await alphaIpc.cwClearMemory(chatKey).catch(() => null);
        setMemory(cleared);
        setMemSummaryDraft("");
        setMemArchDraft("");
        pushToast({ tone: "success", title: "Chat memory cleared" });
      },
    });
  };

  const lineCount = useMemo(() => editorDraft.split("\n").length, [editorDraft]);
  const searchMatchCount = useMemo(() => {
    const q = editorSearch.trim().toLowerCase();
    if (!q) return 0;
    const hay = editorDraft.toLowerCase();
    let count = 0;
    let pos = 0;
    while ((pos = hay.indexOf(q, pos)) >= 0) {
      count += 1;
      pos += q.length;
    }
    return count;
  }, [editorDraft, editorSearch]);

  const previewHtml = useMemo(() => {
    if (!selectedFile) return null;
    const lower = selectedFile.path.toLowerCase();
    if (lower.endsWith(".html") || lower.endsWith(".htm")) return editorDraft;
    if (lower.endsWith(".svg")) {
      return `<!doctype html><html><body style="margin:0;display:flex;align-items:center;justify-content:center;min-height:100vh;background:#fff">${editorDraft}</body></html>`;
    }
    return null;
  }, [selectedFile, editorDraft]);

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
  }, [daemon.activeDaemonSessionId, daemon.messages, daemon.pendingStdin, activeExecution, executionEvents]);

  const diffStats = useMemo(
    () => countDiffStats(diffScope === "chat" ? chatDiffText : gitSnap?.diff ?? ""),
    [diffScope, chatDiffText, gitSnap?.diff]
  );

  const todosList = useMemo(() => {
    const raw = daemon.snapshot?.todos;
    if (!raw) return [];
    const arr = Array.isArray(raw.items) ? raw.items : Array.isArray(raw.todos) ? raw.todos : [];
    return arr.filter((x): x is Record<string, unknown> => Boolean(x && typeof x === "object"));
  }, [daemon.snapshot?.todos]);

  const activeSecondary = SECONDARY_TABS.find((t) => t.id === rightTab) ?? null;

  return (
    <aside
      aria-label="Workspace editor panel"
      className={cn(
        "swiss-surface relative z-10 flex h-full flex-col overflow-hidden",
        isDrawer && "shadow-2xl"
      )}
    >
      {/* 5-Tab Dedicated Editor Header */}
      <div className="relative flex h-12 shrink-0 items-center justify-between gap-1 border-b border-[var(--border-subtle)] px-2">
        <div
          role="tablist"
          aria-label="Editor tabs"
          className="flex h-full min-w-0 flex-1 items-stretch gap-0.5 overflow-x-auto"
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
                  "inline-flex shrink-0 items-center border-b-2 px-2 text-[11.5px] transition-colors cursor-pointer",
                  active
                    ? "border-[var(--accent)] font-semibold text-[var(--accent)]"
                    : "border-transparent font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {t.label}
                {t.id === "code" && editorDirty && (
                  <span className="ml-1 h-1.5 w-1.5 bg-[var(--warning)]" title="Unsaved changes" />
                )}
              </button>
            );
          })}
        </div>

        <div ref={moreMenuRef} className="relative flex h-full shrink-0 items-stretch">
          <button
            type="button"
            onClick={() => setMoreTabsOpen((v) => !v)}
            aria-expanded={moreTabsOpen}
            aria-label="More editor panels"
            title="Memory, Task, Swarm, Workflow, Logs"
            className={cn(
              "inline-flex items-center gap-0.5 border-b-2 px-1.5 text-[11.5px] transition-colors cursor-pointer",
              activeSecondary
                ? "border-[var(--accent)] font-semibold text-[var(--accent)]"
                : "border-transparent font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            )}
          >
            {activeSecondary && <span className="max-w-[56px] truncate">{activeSecondary.label}</span>}
            <MoreHorizontal className="h-3.5 w-3.5" />
          </button>
          {moreTabsOpen && (
            <div className="swiss-popover absolute right-0 top-[calc(100%+2px)] z-50 w-40 p-1 shadow-lg">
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
        {/* FILES TAB */}
        {rightTab === "files" && (
          <div className="flex flex-1 flex-col gap-2.5">
            <div className="flex items-center justify-between gap-2">
              <div className="flex gap-1 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                <button
                  type="button"
                  onClick={() => setFilesScope("chat")}
                  className={cn(
                    "px-2 py-0.5 font-mono text-[10px] uppercase cursor-pointer",
                    filesScope === "chat"
                      ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                      : "text-[var(--text-secondary)]"
                  )}
                >
                  Chat Files
                </button>
                <button
                  type="button"
                  onClick={() => setFilesScope("project")}
                  className={cn(
                    "px-2 py-0.5 font-mono text-[10px] uppercase cursor-pointer",
                    filesScope === "project"
                      ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                      : "text-[var(--text-secondary)]"
                  )}
                >
                  Project
                </button>
              </div>
              <div className="flex items-center gap-1">
                {filesScope === "chat" && (
                  <button
                    type="button"
                    onClick={() => setCreatingFile((v) => !v)}
                    title="New file in chat workspace"
                    className="btn-tertiary btn-icon h-7 w-7"
                  >
                    <FilePlus2 className="h-3.5 w-3.5" />
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void loadFiles()}
                  title="Refresh files"
                  className="btn-tertiary btn-icon h-7 w-7"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            {creatingFile && filesScope === "chat" && (
              <div className="flex gap-1.5">
                <input
                  value={newFileName}
                  onChange={(e) => setNewFileName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void handleCreateChatFile();
                  }}
                  placeholder="notes.md or src/app.ts"
                  className="swiss-input h-7.5 flex-1 px-2 font-mono text-[11px]"
                />
                <button type="button" onClick={() => void handleCreateChatFile()} className="btn-primary btn-sm">
                  Add
                </button>
              </div>
            )}

            {filesScope === "chat" ? (
              !chatKey ? (
                <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                  Start or select a conversation to browse its isolated workspace folder.
                </div>
              ) : chatFiles.length === 0 ? (
                <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                  No isolated files in this chat yet. Save a code snippet or click + to add one.
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                  {chatFiles.map((f) => (
                    <button
                      key={f.path}
                      type="button"
                      disabled={f.is_dir}
                      onClick={() => {
                        setEditorSource("chat");
                        openFileInEditor(f.path);
                      }}
                      className="flex w-full items-center gap-2 px-2.5 py-2 text-left font-mono text-[11.5px] hover:bg-[var(--bg-hover)] disabled:opacity-70 cursor-pointer"
                    >
                      {f.is_dir ? (
                        <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                      ) : (
                        <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                      )}
                      <span className="truncate">{f.path}</span>
                    </button>
                  ))}
                </div>
              )
            ) : !activeProjectId ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No external project linked. Open a project folder from the sidebar tree.
              </div>
            ) : projectFiles.length === 0 ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                Project folder is empty or unreadable.
              </div>
            ) : (
              <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                {projectFiles.map((f) => (
                  <button
                    key={f.path}
                    type="button"
                    disabled={f.is_dir}
                    onClick={() => {
                      setEditorSource("project");
                      openFileInEditor(f.path);
                    }}
                    className="flex w-full items-center gap-2 px-2.5 py-2 text-left font-mono text-[11.5px] hover:bg-[var(--bg-hover)] disabled:opacity-70 cursor-pointer"
                  >
                    {f.is_dir ? (
                      <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                    ) : (
                      <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                    )}
                    <span className="truncate">{f.name}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {/* CODE TAB — Line Numbers, Syntax View, In-File Search, Dirty Dot, Ctrl+S */}
        {rightTab === "code" && (
          <div className="flex min-h-0 flex-1 flex-col gap-2">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5 truncate font-mono text-[11.5px] font-semibold text-[var(--text-primary)]">
                  {editorDirty && <span className="h-1.5 w-1.5 shrink-0 bg-[var(--warning)]" />}
                  <span className="truncate">
                    {selectedFile?.path || activePreviewFile || "No file open"}
                  </span>
                </div>
                <div className="font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                  {editorSource === "snippet"
                    ? "Chat snippet (unsaved)"
                    : editorSource === "chat"
                      ? "Isolated chat file"
                      : "Linked project file"}
                  {editorDirty ? " · modified" : ""}
                </div>
              </div>
              {selectedFile && (
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    onClick={() => setEditorSearchOpen((v) => !v)}
                    title="Find in file (Ctrl+F)"
                    className="btn-tertiary btn-icon h-7 w-7"
                  >
                    <Search className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditorViewMode((m) => (m === "edit" ? "syntax" : "edit"))}
                    className="btn-secondary btn-sm font-mono text-[10px]"
                  >
                    {editorViewMode === "edit" ? "Syntax" : "Edit"}
                  </button>
                  {editorDirty && (
                    <button
                      type="button"
                      onClick={() => {
                        setEditorDraft(selectedFile.content);
                        setEditorDirty(false);
                      }}
                      title="Revert unsaved edits"
                      className="btn-tertiary btn-icon h-7 w-7"
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={editorSource !== "snippet" && (!editorDirty || editorSaving)}
                    onClick={() => void handleSaveEditorFile()}
                    className="btn-primary btn-sm shrink-0 gap-1"
                  >
                    <Save className="h-3 w-3" />
                    <span>{editorSaving ? "Saving…" : "Save"}</span>
                  </button>
                </div>
              )}
            </div>

            {editorSource === "snippet" && selectedFile && (
              <div className="flex items-center gap-1.5">
                <input
                  value={snippetSavePath}
                  onChange={(e) => setSnippetSavePath(e.target.value)}
                  placeholder="Save path inside chat files…"
                  className="swiss-input h-7 flex-1 px-2 font-mono text-[11px]"
                />
              </div>
            )}

            {editorSearchOpen && selectedFile && (
              <div className="flex items-center gap-1.5">
                <input
                  autoFocus
                  value={editorSearch}
                  onChange={(e) => setEditorSearch(e.target.value)}
                  placeholder="Find in file…"
                  className="swiss-input h-7 flex-1 px-2 font-mono text-[11px]"
                />
                <span className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)]">
                  {editorSearch.trim() ? `${searchMatchCount} match${searchMatchCount === 1 ? "" : "es"}` : ""}
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setEditorSearch("");
                    setEditorSearchOpen(false);
                  }}
                  className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            )}

            {editorLoading ? (
              <div className="flex items-center gap-2 py-8 text-[12px] text-[var(--text-secondary)]">
                <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" /> Loading file…
              </div>
            ) : editorError ? (
              <div className="border border-[var(--error)]/40 bg-[var(--error)]/10 p-2.5 text-[11.5px] text-[var(--error)]">
                {editorError}
              </div>
            ) : !selectedFile ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-10 text-center text-[12px] text-[var(--text-secondary)]">
                Click any code card&apos;s <strong>Open in Editor</strong> button or choose a file from <strong>Files</strong>.
              </div>
            ) : editorViewMode === "syntax" ? (
              <div className="min-h-0 flex-1 overflow-auto">
                <CodeBlock code={editorDraft} language={activeSnippet?.language || inferLang(selectedFile.path)} />
              </div>
            ) : (
              <div className="flex min-h-[340px] flex-1 overflow-hidden border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                <div
                  ref={gutterRef}
                  aria-hidden="true"
                  className="w-10 shrink-0 select-none overflow-hidden border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] py-3 pr-2 text-right font-mono text-[10.5px] leading-[1.6] text-[var(--text-secondary)]"
                >
                  {Array.from({ length: lineCount }, (_, i) => (
                    <div key={i}>{i + 1}</div>
                  ))}
                </div>
                <textarea
                  ref={textareaRef}
                  value={editorDraft}
                  onChange={(e) => {
                    setEditorDraft(e.target.value);
                    setEditorDirty(e.target.value !== selectedFile.content);
                  }}
                  onScroll={(e) => {
                    if (gutterRef.current) gutterRef.current.scrollTop = e.currentTarget.scrollTop;
                  }}
                  onKeyDown={(e) => {
                    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
                      e.preventDefault();
                      void handleSaveEditorFile();
                    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
                      e.preventDefault();
                      setEditorSearchOpen(true);
                    }
                  }}
                  spellCheck={false}
                  className="min-h-[340px] w-full flex-1 resize-none bg-transparent p-3 font-mono text-[11.5px] leading-[1.6] text-[var(--text-primary)] focus:outline-none"
                />
              </div>
            )}
          </div>
        )}

        {/* DIFF TAB — Conversation Changes vs Shared Repo Git Diff */}
        {rightTab === "diffs" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex gap-1 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                <button
                  type="button"
                  onClick={() => setDiffScope("chat")}
                  className={cn(
                    "px-2 py-0.5 font-mono text-[10px] uppercase cursor-pointer",
                    diffScope === "chat"
                      ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                      : "text-[var(--text-secondary)]"
                  )}
                >
                  This Chat ({chatChanges.length})
                </button>
                <button
                  type="button"
                  onClick={() => setDiffScope("repo")}
                  className={cn(
                    "px-2 py-0.5 font-mono text-[10px] uppercase cursor-pointer",
                    diffScope === "repo"
                      ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                      : "text-[var(--text-secondary)]"
                  )}
                >
                  Repo Git ({gitSnap?.files.length ?? 0})
                </button>
              </div>
              <button
                type="button"
                onClick={() => void loadGitAndChanges()}
                className="btn-secondary btn-sm gap-1 font-mono text-[10.5px]"
              >
                <RefreshCw className={cn("h-3 w-3", gitLoading && "animate-spin")} />
                Refresh
              </button>
            </div>

            {(diffStats.additions > 0 || diffStats.deletions > 0) && (
              <div className="flex items-center gap-2 font-mono text-[10.5px]">
                <span className="text-[var(--success)]">+{diffStats.additions}</span>
                <span className="text-[var(--error)]">-{diffStats.deletions}</span>
              </div>
            )}

            {diffScope === "chat" ? (
              chatChanges.length === 0 ? (
                <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                  No isolated file changes recorded for this conversation yet.
                </div>
              ) : (
                <>
                  <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                    {chatChanges.map((ch) => (
                      <button
                        key={`${ch.path}-${ch.timestamp_ms}`}
                        type="button"
                        onClick={async () => {
                          setSelectedChatDiffFile(ch.path);
                          if (chatKey) {
                            const d = await alphaIpc.cwDiffFile(chatKey, ch.path).catch(() => "");
                            setChatDiffText(d);
                          }
                        }}
                        className={cn(
                          "flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left font-mono text-[11px] hover:bg-[var(--bg-hover)] cursor-pointer",
                          selectedChatDiffFile === ch.path && "bg-[var(--accent-soft)] text-[var(--accent)]"
                        )}
                      >
                        <span className="truncate">{ch.path}</span>
                        <span className="shrink-0 text-[9.5px] uppercase text-[var(--text-secondary)]">{ch.status}</span>
                      </button>
                    ))}
                  </div>
                  <DiffLines diff={chatDiffText} />
                </>
              )
            ) : !activeProjectId ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                Link a project folder to inspect shared Git repository diffs.
              </div>
            ) : (
              <>
                {gitError && (
                  <div className="border border-[var(--error)]/40 bg-[var(--error)]/10 p-2.5 text-[11.5px] text-[var(--error)]">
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
                            className="flex items-center justify-between gap-2 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-[11.5px]"
                          >
                            <button
                              type="button"
                              onClick={() => openFileInEditor(f.path)}
                              className="min-w-0 flex-1 truncate text-left font-mono hover:text-[var(--accent)] cursor-pointer"
                            >
                              {f.path}
                            </button>
                            <button
                              type="button"
                              title="Revert file"
                              onClick={() =>
                                askConfirm({
                                  title: `Revert ${f.path}?`,
                                  description: "Discards uncommitted working tree changes for this file.",
                                  confirmLabel: "Revert",
                                  danger: true,
                                  onConfirm: async () => {
                                    const msg = await alphaIpc.gitRevertFile(activeProjectId, f.path);
                                    pushToast({ tone: "success", title: "Reverted", description: msg });
                                    await loadGitAndChanges();
                                  },
                                })
                              }
                              className="shrink-0 p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                            >
                              <RotateCcw className="h-3 w-3" />
                            </button>
                            <button
                              type="button"
                              onClick={async () => {
                                await alphaIpc.gitStageFiles(activeProjectId, [f.path], f.staged);
                                await loadGitAndChanges();
                              }}
                              className="shrink-0 border border-[var(--border-subtle)] px-2 py-0.5 font-mono text-[10px] hover:border-[var(--accent)] cursor-pointer"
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
                        className="swiss-input h-8 flex-1 px-2.5 text-[12px]"
                      />
                      <button
                        type="button"
                        disabled={!commitMsg.trim()}
                        onClick={() => void handleCommit()}
                        className="btn-primary btn-sm gap-1"
                      >
                        <GitCommitHorizontal className="h-3.5 w-3.5" />
                        Commit
                      </button>
                    </div>
                  </>
                )}
              </>
            )}
          </div>
        )}

        {/* PREVIEW TAB — Sandboxed HTML / SVG / Localhost URL */}
        {rightTab === "preview" && (
          <div className="flex flex-1 flex-col gap-2.5">
            <div className="flex items-center gap-1.5">
              <input
                value={previewUrl}
                onChange={(e) => setPreviewUrl(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && /^https?:\/\/(localhost|127\.0\.0\.1)(:\d+)?/i.test(previewUrl.trim())) {
                    setActivePreviewUrl(previewUrl.trim());
                  }
                }}
                placeholder="http://localhost:5173"
                className="swiss-input h-8 flex-1 px-2.5 font-mono text-[11px]"
              />
              <button
                type="button"
                onClick={() => {
                  const trimmed = previewUrl.trim();
                  if (!trimmed) {
                    setActivePreviewUrl(null);
                    return;
                  }
                  if (!/^https?:\/\/(localhost|127\.0\.0\.1)(:\d+)?/i.test(trimmed)) {
                    pushToast({
                      tone: "error",
                      title: "Only localhost URLs or local HTML/SVG files are previewed safely.",
                    });
                    return;
                  }
                  setActivePreviewUrl(trimmed);
                }}
                className="btn-primary btn-sm gap-1"
              >
                <Eye className="h-3.5 w-3.5" />
                Load
              </button>
            </div>

            {activePreviewUrl ? (
              <iframe
                title="Localhost preview"
                src={activePreviewUrl}
                sandbox="allow-scripts allow-same-origin allow-forms"
                className="min-h-[380px] flex-1 border border-[var(--border-subtle)] bg-white"
              />
            ) : previewHtml ? (
              <iframe
                title={`Preview ${selectedFile?.path ?? ""}`}
                srcDoc={previewHtml}
                sandbox="allow-scripts"
                className="min-h-[380px] flex-1 border border-[var(--border-subtle)] bg-white"
              />
            ) : (
              <div className="border border-dashed border-[var(--border-subtle)] px-4 py-12 text-center text-[12px] text-[var(--text-secondary)]">
                Open an <code>.html</code> or <code>.svg</code> file in the <strong>Code</strong> tab, or enter a local dev server URL (e.g. <code>http://localhost:5173</code>).
              </div>
            )}
          </div>
        )}

        {/* TERMINAL TAB — Real workspace command runner */}
        {rightTab === "terminal" && (
          <div className="flex flex-1 flex-col gap-2.5">
            <div className="flex items-center justify-between">
              <span className="flex items-center gap-1.5 font-mono text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                <TerminalIcon className="h-3.5 w-3.5 text-[var(--accent)]" />
                Command Runner
              </span>
              {termHistory.length > 0 && (
                <button
                  type="button"
                  onClick={() => setTermHistory([])}
                  className="font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                >
                  Clear
                </button>
              )}
            </div>

            {!activeProjectId ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                Select or link a project folder in the sidebar to run commands inside it.
              </div>
            ) : (
              <>
                <div className="flex gap-1.5">
                  <input
                    value={termCmd}
                    onChange={(e) => setTermCmd(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !termBusy) void handleRunTerminal();
                    }}
                    placeholder="e.g. git status, npm test, cargo check"
                    className="swiss-input h-8.5 flex-1 px-2.5 font-mono text-[11.5px]"
                  />
                  <button
                    type="button"
                    disabled={termBusy || !termCmd.trim()}
                    onClick={() => void handleRunTerminal()}
                    className="btn-primary btn-sm gap-1"
                  >
                    {termBusy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Play className="h-3 w-3" />}
                    Run
                  </button>
                </div>

                <div className="flex-1 space-y-2 overflow-y-auto">
                  {termHistory.length === 0 ? (
                    <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                      Output from commands executed in this project will appear here.
                    </div>
                  ) : (
                    termHistory.map((h) => (
                      <div key={h.id} className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[11px]">
                        <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono">
                          <span className="truncate font-semibold">&gt; {h.command}</span>
                          <span className={cn("shrink-0 text-[10px]", h.ok ? "text-[var(--success)]" : "text-[var(--error)]")}>
                            exit {h.exitCode ?? "?"} · {h.durationMs}ms
                          </span>
                        </div>
                        {h.stdout && (
                          <pre className="max-h-48 overflow-auto whitespace-pre-wrap p-2 font-mono text-[10.5px] text-[var(--text-primary)]">
                            {h.stdout}
                          </pre>
                        )}
                        {h.stderr && (
                          <pre className="max-h-40 overflow-auto whitespace-pre-wrap border-t border-[var(--border-subtle)] bg-[var(--error)]/5 p-2 font-mono text-[10.5px] text-[var(--error)]">
                            {h.stderr}
                          </pre>
                        )}
                      </div>
                    ))
                  )}
                </div>
              </>
            )}
          </div>
        )}

        {/* MEMORY TAB — Per-Conversation Isolated Persistent Memory */}
        {rightTab === "memory" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="flex items-center gap-1.5 text-[13px] font-semibold">
                <Brain className="h-4 w-4 text-[var(--accent)]" />
                Chat Memory
              </span>
              {chatKey && (
                <button
                  type="button"
                  onClick={handleClearMemory}
                  className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--error)] hover:underline cursor-pointer"
                >
                  <Trash2 className="h-3 w-3" /> Clear
                </button>
              )}
            </div>

            {!chatKey ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                Select or start a conversation to inspect its isolated memory.
              </div>
            ) : memLoading ? (
              <div className="flex items-center gap-2 py-6 text-[12px] text-[var(--text-secondary)]">
                <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" /> Loading memory…
              </div>
            ) : (
              <>
                <div className="space-y-1.5">
                  <label className="type-eyebrow">Summary</label>
                  <textarea
                    value={memSummaryDraft}
                    onChange={(e) => setMemSummaryDraft(e.target.value)}
                    rows={2}
                    placeholder="Conversation context summary…"
                    className="swiss-input w-full px-2.5 py-1.5 text-[12px]"
                  />
                  <label className="type-eyebrow">Architecture Notes</label>
                  <textarea
                    value={memArchDraft}
                    onChange={(e) => setMemArchDraft(e.target.value)}
                    rows={2}
                    placeholder="Architecture decisions specific to this chat…"
                    className="swiss-input w-full px-2.5 py-1.5 text-[12px]"
                  />
                  <button type="button" onClick={() => void handleSaveMemoryText()} className="btn-primary btn-sm">
                    Save Notes
                  </button>
                </div>

                <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3">
                  <label className="type-eyebrow">Add Memory Entry</label>
                  <div className="flex gap-1.5">
                    <select
                      value={memNoteKind}
                      onChange={(e) => setMemNoteKind(e.target.value as typeof memNoteKind)}
                      className="swiss-input h-8 px-2 font-mono text-[10.5px]"
                    >
                      <option value="decisions">Decision</option>
                      <option value="constraints">Constraint</option>
                      <option value="instructions">Instruction</option>
                      <option value="tasks">Task</option>
                    </select>
                    <input
                      value={memNoteText}
                      onChange={(e) => setMemNoteText(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void handleAddMemoryNote();
                      }}
                      placeholder="Add isolated note…"
                      className="swiss-input h-8 flex-1 px-2 text-[11.5px]"
                    />
                    <button type="button" onClick={() => void handleAddMemoryNote()} className="btn-secondary btn-sm">
                      Add
                    </button>
                  </div>
                </div>

                {(["decisions", "constraints", "instructions", "tasks", "relevant_files", "progress"] as const).map((k) => {
                  const items = memory?.[k] ?? [];
                  if (items.length === 0) return null;
                  return (
                    <div key={k} className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
                      <div className="mb-1 font-mono text-[10px] font-semibold uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                        {k.replace("_", " ")} ({items.length})
                      </div>
                      <ul className="list-disc space-y-0.5 pl-4 text-[11.5px] text-[var(--text-primary)]">
                        {items.map((it, i) => (
                          <li key={i}>{it}</li>
                        ))}
                      </ul>
                    </div>
                  );
                })}
              </>
            )}
          </div>
        )}

        {/* TASK TIMELINE TAB */}
        {rightTab === "timeline" && (
          <div className="flex flex-1 flex-col">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                Live Execution Timeline
              </span>
              <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                {timelineItems.length} events
              </span>
            </div>

            {timelineItems.length === 0 ? (
              <div className="flex flex-1 flex-col items-center justify-center px-4 py-12 text-center">
                <Sparkles className="mb-3 h-7 w-7 text-[var(--text-primary)]/75" />
                <div className="text-[14px] font-semibold">No execution yet</div>
                <div className="mt-1 text-[12px] text-[var(--text-secondary)]">
                  Start your agent to see live tool steps.
                </div>
              </div>
            ) : (
              <div className="space-y-2">
                {timelineItems.map((item) => {
                  const isOpen = expandedTimelineId === item.id;
                  return (
                    <div key={item.id} className="overflow-hidden border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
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
                          <div className="truncate font-mono text-[11.5px] font-semibold">{item.title}</div>
                          <div className="truncate text-[11px] text-[var(--text-secondary)]">{item.subtitle}</div>
                        </div>
                        {item.detail &&
                          (isOpen ? (
                            <ChevronDown className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                          ) : (
                            <ChevronRight className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                          ))}
                      </button>
                      {isOpen && item.detail && (
                        <pre className="max-h-56 overflow-auto whitespace-pre-wrap break-words border-t border-[var(--border-subtle)] p-2.5 font-mono text-[10.5px]">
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

        {/* SWARM TAB */}
        {rightTab === "agents" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold">Live Swarm Agents ({agents?.agents.length ?? 0})</span>
              <button
                type="button"
                onClick={() => setWorkspaceMode("swarm")}
                className="font-mono text-[10.5px] text-[var(--accent)] hover:underline cursor-pointer"
              >
                Full View →
              </button>
            </div>
            {(agents?.agents ?? []).length === 0 ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No active swarm workers.
              </div>
            ) : (
              <div className="space-y-2">
                {(agents?.agents ?? []).map((a) => (
                  <div key={a.id} className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex min-w-0 items-center gap-1.5 text-[12px] font-semibold">
                        <Bot className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                        <span className="truncate">{a.label || a.id.slice(0, 10)}</span>
                      </span>
                      <span className="bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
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

        {/* WORKFLOW TAB */}
        {rightTab === "workflow" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold">
                Workflow Tasks ({(agents?.tasks.length ?? 0) + todosList.length})
              </span>
              <button
                type="button"
                onClick={() => setWorkspaceMode("workflow")}
                className="font-mono text-[10.5px] text-[var(--accent)] hover:underline cursor-pointer"
              >
                DAG Canvas →
              </button>
            </div>
            {todosList.length === 0 && (agents?.tasks.length ?? 0) === 0 ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No active workflow tasks yet.
              </div>
            ) : (
              <div className="space-y-1.5">
                {todosList.map((td, idx) => (
                  <div key={`td-${idx}`} className="flex items-start gap-2 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11.5px]">
                    <Check
                      className={cn(
                        "mt-0.5 h-3.5 w-3.5 shrink-0",
                        td.status === "completed" || td.done ? "text-[var(--success)]" : "text-[var(--text-secondary)]/45"
                      )}
                    />
                    <span>{String(td.content ?? td.title ?? td.text ?? "Task")}</span>
                  </div>
                ))}
                {(agents?.tasks ?? []).map((t) => (
                  <div key={t.id} className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2">
                    <div className="flex items-center gap-1.5 text-[11.5px] font-semibold">
                      <GitBranch className="h-3 w-3 text-[var(--accent)]" />
                      <span className="truncate">{t.content}</span>
                    </div>
                    <div className="mt-0.5 font-mono text-[10px] text-[var(--text-secondary)]">{t.status}</div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* PERMISSIONS TAB (kept accessible if opened programmatically) */}
        {rightTab === "permissions" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold">Security & Access</span>
              {isTauriRuntime() && (
                <button
                  type="button"
                  onClick={() => void alphaIpc.visionEmbeddedAction("emergency_stop", "User stop")}
                  className="inline-flex items-center gap-1 bg-[var(--error)] px-2.5 py-1 text-[10.5px] font-semibold text-white cursor-pointer"
                >
                  <OctagonAlert className="h-3 w-3" /> E-Stop
                </button>
              )}
            </div>
            {daemon.pendingStdin && (
              <div className="space-y-2 border border-[var(--warning)]/50 bg-[var(--bg-canvas)] p-3">
                <div className="text-[12px] font-semibold">Pending Approval</div>
                <div className="text-[11.5px] text-[var(--text-secondary)]">{daemon.pendingStdin.prompt}</div>
                <div className="flex gap-1.5">
                  <input value={stdinReply} onChange={(e) => setStdinReply(e.target.value)} placeholder="y / n" className="swiss-input h-8 flex-1 px-2 text-[12px]" />
                  <button
                    type="button"
                    onClick={() => {
                      void daemon.submitStdin(stdinReply || "y");
                      setStdinReply("");
                    }}
                    className="btn-primary btn-sm"
                  >
                    Send
                  </button>
                </div>
              </div>
            )}
            {vision?.pending_approval && (
              <div className="space-y-2 border border-[var(--accent)]/40 bg-[var(--accent-soft)] p-3">
                <div className="flex items-center gap-1.5 text-[12px] font-semibold">
                  <ShieldCheck className="h-4 w-4 text-[var(--accent)]" />
                  Alpha Vision Approval
                </div>
                <div className="text-[11.5px] text-[var(--text-secondary)]">
                  {vision.pending_approval.action_summary || vision.pending_approval.reason}
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={async () => {
                      await alphaIpc.visionConfirm(vision.pending_approval!.ticket_id, true);
                      await refreshVision();
                    }}
                    className="btn-primary btn-sm flex-1"
                  >
                    Approve
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      await alphaIpc.visionConfirm(vision.pending_approval!.ticket_id, false);
                      await refreshVision();
                    }}
                    className="btn-secondary btn-sm flex-1"
                  >
                    Deny
                  </button>
                </div>
              </div>
            )}
            <div className="space-y-1.5">
              <div className="type-eyebrow">Tool Access ({daemon.tools.length})</div>
              {daemon.tools.map((tool, i) => {
                const name = String(tool.name ?? `tool-${i}`);
                const disabled = daemon.disabledTools.includes(name);
                return (
                  <div key={name} className="flex items-center justify-between gap-2 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2">
                    <span className="flex min-w-0 items-center gap-2 font-mono text-[11px]">
                      <Wrench className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                      <span className="truncate">{name}</span>
                    </span>
                    <button
                      type="button"
                      onClick={() => void daemon.toggleTool(name, disabled)}
                      className={cn(
                        "px-2 py-0.5 font-mono text-[10px] font-semibold cursor-pointer",
                        disabled ? "bg-[var(--bg-active)] text-[var(--text-secondary)]" : "bg-[var(--success)]/15 text-[var(--success)]"
                      )}
                    >
                      {disabled ? "Blocked" : "Allowed"}
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* LOGS TAB */}
        {rightTab === "logs" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <span className="flex items-center gap-1.5 text-[13px] font-semibold">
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
              <div className="space-y-1 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 font-mono text-[10.5px]">
                <div className="flex justify-between">
                  <span className="text-[var(--text-secondary)]">Runtime</span>
                  <span>{overview.platform_os} / {overview.platform_arch}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-[var(--text-secondary)]">Daemons</span>
                  <span>{overview.active_daemon_count}</span>
                </div>
              </div>
            )}

            {activity.length === 0 ? (
              <div className="border border-dashed border-[var(--border-subtle)] px-3 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                No runtime activity logs recorded yet.
              </div>
            ) : (
              <div className="space-y-1.5">
                {activity.slice(0, 40).map((ev) => (
                  <div key={ev.id} className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11px]">
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate font-semibold">{ev.title}</span>
                      <span className="shrink-0 font-mono text-[9.5px] text-[var(--text-secondary)]">{ev.event_type}</span>
                    </div>
                    {ev.detail && <div className="mt-0.5 line-clamp-2 text-[var(--text-secondary)]">{ev.detail}</div>}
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
