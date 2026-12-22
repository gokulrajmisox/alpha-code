import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion, useReducedMotion } from "framer-motion";
import {
  AlertTriangle,
  ArrowUpRight,
  Brain,
  ChevronDown,
  ChevronRight,
  CircleDashed,
  FolderOpen,
  GitFork,
  Link2,
  Loader2,
  Minimize2,
  RotateCcw,
  Undo2,
  Unlink2,
} from "lucide-react";
import { MarkdownContent } from "../components/chat/MarkdownContent";
import { useAppStore } from "../lib/app-store";
import { DRAFT_CHAT_KEY, useChatModels } from "../lib/chat-model-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";
import { usePermissions } from "../lib/permissions-store";
import type {
  ConversationFileChange,
  ConversationWorkspaceMeta,
  DaemonToolCard,
  GitDiffSnapshot,
} from "../lib/types";
import { cn } from "../lib/utils";
import { CompactSwarmInspector } from "./CompactSwarmInspector";
import { ExecutionActivity } from "./ExecutionActivity";
import { FileChangesSummary } from "./FileChangesSummary";
import { PromptComposer } from "./PromptComposer";

interface QuickActionDef {
  id: string;
  index: string;
  title: string;
  subtitle: string;
  prompt: string;
  openTab?: "diffs" | "code" | "timeline";
}

const SUGGESTIONS: QuickActionDef[] = [
  {
    id: "inspect-repo",
    index: "01",
    title: "Inspect repository",
    subtitle: "Map architecture, crates, and workspace status.",
    prompt: "Inspect this repository architecture, key modules, and current workspace status.",
  },
  {
    id: "review-changes",
    index: "02",
    title: "Review changes",
    subtitle: "Audit working tree diffs and staged commits.",
    prompt: "/diff",
    openTab: "diffs",
  },
  {
    id: "explore-tools",
    index: "03",
    title: "Explore tools",
    subtitle: "List active tools, skills, and slash commands.",
    prompt: "/help",
    openTab: "timeline",
  },
];

function formatElapsed(startMs: number, nowMs: number): string {
  const sec = Math.max(1, Math.round((nowMs - startMs) / 1000));
  if (sec < 60) return `${sec}s`;
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}m ${s}s`;
}

function formatMessageTime(ts?: string): string {
  if (!ts) return "";
  const d = new Date(ts);
  if (!Number.isFinite(d.getTime())) return "";
  return d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}

interface ParsedProviderError {
  headline: string;
  hint: string;
  raw: string;
}

function parseProviderError(raw: string): ParsedProviderError {
  const text = raw.trim();
  const lower = text.toLowerCase();

  if (lower.includes("model_not_supported") || lower.includes("model not supported")) {
    const isCopilot = lower.includes("copilot");
    return {
      headline: isCopilot
        ? "Model not supported by GitHub Copilot"
        : "Selected model is not supported by this provider",
      hint: isCopilot
        ? "GitHub Copilot requires its own dot-separated catalog model IDs (e.g. claude-sonnet-4.6, gpt-5.4). Pick a compatible model in the prompt bar below."
        : "Choose a model supported by the active provider in the prompt bar below and try again.",
      raw: text,
    };
  }
  if (lower.includes("401") || lower.includes("unauthorized") || lower.includes("invalid api key")) {
    return {
      headline: "Authentication required",
      hint: "Sign in or update credentials for this provider in Settings → Models & CLI.",
      raw: text,
    };
  }
  if (lower.includes("429") || lower.includes("rate limit")) {
    return {
      headline: "Provider rate limit reached",
      hint: "Wait a moment and retry, or switch this chat to another connected model.",
      raw: text,
    };
  }
  if (lower.includes("404") && lower.includes("model")) {
    return {
      headline: "Model not found on provider",
      hint: "Refresh the model catalog or choose an available model in the prompt bar below.",
      raw: text,
    };
  }

  // Strip raw JSON envelope from headline when present
  const jsonStart = text.indexOf("{");
  const cleanPrefix = jsonStart > 0 ? text.slice(0, jsonStart).replace(/:\s*$/, "").trim() : text;
  let innerMsg = "";
  if (jsonStart >= 0) {
    try {
      const parsed = JSON.parse(text.slice(jsonStart));
      innerMsg =
        parsed?.error?.message ||
        (typeof parsed?.error === "string" ? parsed.error : "") ||
        parsed?.message ||
        "";
    } catch {
      innerMsg = "";
    }
  }
  return {
    headline: cleanPrefix.slice(0, 140) || "Request failed",
    hint: innerMsg || "Inspect technical details below or switch to another model in the prompt bar.",
    raw: text,
  };
}

function ProviderErrorCard({ error }: { error: string }) {
  const [detailsOpen, setDetailsOpen] = useState(false);
  const parsed = useMemo(() => parseProviderError(error), [error]);

  return (
    <div className="rounded-2xl border border-[var(--error)]/45 bg-[var(--bg-surface)] px-4 py-3 text-[12.5px] shadow-[0_1px_2px_rgba(17,17,17,0.04)]">
      <div className="flex items-start gap-2.5">
        <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--error)]" />
        <div className="min-w-0 flex-1 space-y-1">
          <div className="font-semibold text-[var(--text-primary)]">{parsed.headline}</div>
          <div className="text-[12px] leading-[1.5] text-[var(--text-secondary)]">
            {parsed.hint}
          </div>
          <button
            type="button"
            onClick={() => setDetailsOpen((v) => !v)}
            className="inline-flex items-center gap-1 pt-0.5 font-mono text-[10.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            {detailsOpen ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3" />}
            Technical details
          </button>
          {detailsOpen && (
            <pre className="mt-1.5 max-h-36 overflow-auto border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2 font-mono text-[10.5px] text-[var(--text-primary)] whitespace-pre-wrap break-all">
              {parsed.raw}
            </pre>
          )}
        </div>
      </div>
    </div>
  );
}

export function MainWorkspace() {
  const {
    projects,
    activeProjectId,
    activeConversation,
    activeConversationId,
    activeMessages,
    activeExecution,
    createNewChat,
    settings,
    setComposerPrefill,
    upsertExecution,
    pushToast,
    loadConversationMessages,
  } = useAppStore();
  const chatModels = useChatModels();
  const daemon = useDaemonStore();
  const perms = usePermissions();
  const { openRightTab, openFileInEditor, openSnippetInEditor, openFileDiff } = useLayout();
  const reduced = useReducedMotion();

  const [chatWsMeta, setChatWsMeta] = useState<ConversationWorkspaceMeta | null>(null);
  const [chatFileChanges, setChatFileChanges] = useState<ConversationFileChange[]>([]);
  const [compacting, setCompacting] = useState(false);
  const [compactedNotice, setCompactedNotice] = useState(false);
  const [runStartedAt, setRunStartedAt] = useState<number | null>(null);
  const [lastElapsedLabel, setLastElapsedLabel] = useState<string | undefined>(undefined);
  const [nowTick, setNowTick] = useState(() => Date.now());
  const [routeError, setRouteError] = useState<string | null>(null);
  const endRef = useRef<HTMLDivElement | null>(null);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const usingDaemon = Boolean(daemon.activeDaemonSessionId);
  const currentChatKey = usingDaemon
    ? `daemon:${daemon.activeDaemonSessionId}`
    : activeConversationId
      ? `local:${activeConversationId}`
      : DRAFT_CHAT_KEY;
  const activeChatModel = chatModels.getChatModel(currentChatKey);

  const isRunning = usingDaemon
    ? Boolean(daemon.snapshot?.is_processing)
    : Boolean(
        activeExecution &&
          !["COMPLETED", "FAILED", "CANCELLED", "TIMED_OUT", "BUDGET_EXCEEDED"].includes(
            activeExecution.status
          )
      );

  useEffect(() => {
    if (isRunning && runStartedAt === null) {
      setRunStartedAt(Date.now());
    } else if (!isRunning && runStartedAt !== null) {
      setLastElapsedLabel(formatElapsed(runStartedAt, Date.now()));
      setRunStartedAt(null);
    }
  }, [isRunning, runStartedAt]);

  useEffect(() => {
    if (!isRunning) return;
    const id = window.setInterval(() => setNowTick(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [isRunning]);

  const activeConversationIdOnly = daemon.activeDaemonSessionId || activeConversationId || "";
  const activeChatTitle = daemon.activeDaemonSessionId
    ? daemon.snapshot?.title || "New Conversation"
    : activeConversation?.title || "New Conversation";

  const refreshConversationWorkspace = useCallback(async () => {
    if (!isTauriRuntime() || !activeConversationIdOnly) {
      setChatWsMeta(null);
      setChatFileChanges([]);
      return;
    }
    try {
      const meta = await alphaIpc.cwEnsureWorkspace(
        activeConversationIdOnly,
        activeChatTitle,
        null
      );
      setChatWsMeta(meta);
      const changes = await alphaIpc.cwGetFileChanges(activeConversationIdOnly);
      setChatFileChanges(changes);
    } catch {
      setChatWsMeta(null);
      setChatFileChanges([]);
    }
  }, [activeConversationIdOnly, activeChatTitle]);

  useEffect(() => {
    void refreshConversationWorkspace();
  }, [refreshConversationWorkspace, isRunning]);

  const chatChangesSnapshot = useMemo<GitDiffSnapshot | null>(() => {
    if (chatFileChanges.length === 0) return null;
    return {
      is_git_repo: false,
      branch: "",
      files: chatFileChanges.map((ch) => ({
        path: ch.path,
        status: ch.status,
        index_status: ch.status === "added" ? "A" : ch.status === "deleted" ? "D" : "M",
        worktree_status: " ",
        staged: false,
        unstaged: true,
      })),
      diff: "",
      status_lines: [],
      recent_commits: [],
    };
  }, [chatFileChanges]);

  const displayMessages = useMemo(() => {
    if (usingDaemon) return daemon.messages;
    return activeMessages.map((m) => ({
      id: m.id,
      role: (m.role === "user" || m.role === "system" ? m.role : "assistant") as
        | "user"
        | "assistant"
        | "system",
      content: m.content,
      reasoning: undefined as string | undefined,
      reasoningDone: true,
      timestamp: m.created_at,
      tools: undefined as DaemonToolCard[] | undefined,
    }));
  }, [usingDaemon, daemon.messages, activeMessages]);

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [displayMessages.length, activeExecution?.output_text, isRunning]);

  const handleRevertFile = async (relativePath: string) => {
    if (!isTauriRuntime()) return;
    if (chatWsMeta?.linked_workspace_path && activeProjectId) {
      try {
        const msg = await alphaIpc.gitRevertFile(activeProjectId, relativePath);
        pushToast({ tone: "success", title: "File reverted", description: msg });
        await refreshConversationWorkspace();
      } catch (err) {
        pushToast({ tone: "error", title: "Revert failed", description: String(err) });
      }
      return;
    }
    pushToast({
      tone: "info",
      title: "Open Diff to inspect isolated file history",
      description: `File "${relativePath}" belongs to this chat's isolated workspace.`,
    });
    openFileDiff(relativePath);
  };

  const handleCompact = async () => {
    setCompacting(true);
    setCompactedNotice(false);
    try {
      await daemon.compactActive();
      setCompactedNotice(true);
      window.setTimeout(() => setCompactedNotice(false), 6000);
    } finally {
      setCompacting(false);
    }
  };

  /**
   * Ensure the daemon session is strictly aligned with THIS chat's saved provider+model.
   * Returns false (never silently switching to another provider/model!) if route sync fails.
   */
  const applyChatRouteBeforeSend = async (sessionKey: string): Promise<boolean> => {
    const sel = chatModels.getChatModel(sessionKey) ?? activeChatModel;
    if (!sel || sel.alpha_swarm || !sel.model) return true;

    const currentModel = (daemon.snapshot?.model || "").trim().toLowerCase();
    const currentProvider = (daemon.snapshot?.provider || "").trim().toLowerCase();
    if (
      currentModel === sel.model.trim().toLowerCase() &&
      (!sel.provider || currentProvider.includes(sel.provider.trim().toLowerCase()))
    ) {
      return true;
    }

    const effectiveMethod =
      sel.api_method && sel.api_method !== "current" && sel.api_method !== "orchestrator"
        ? sel.api_method
        : sel.provider;

    const res =
      effectiveMethod && sel.provider && sel.provider !== "daemon"
        ? await daemon.setRoute({
            model: sel.model,
            providerLabel: sel.provider,
            apiMethod: effectiveMethod,
            detail: sel.detail,
          })
        : await daemon.setModel(sel.model);

    if (!res.ok) {
      setRouteError(
        res.error ||
          `Could not route this chat to ${sel.provider} / ${sel.model}. Pick a supported model in the prompt bar.`
      );
      return false;
    }
    setRouteError(null);
    return true;
  };

  const resolveEffectiveWorkingDir = useCallback(
    async (convId: string, titleHint: string): Promise<string | null> => {
      if (!isTauriRuntime()) return null;
      const meta =
        chatWsMeta && chatWsMeta.conversation_id === convId
          ? chatWsMeta
          : await alphaIpc.cwEnsureWorkspace(convId, titleHint, null).catch(() => null);
      if (meta?.linked_workspace_path) return meta.linked_workspace_path;
      if (meta?.folder_path) return `${meta.folder_path.replace(/[\\/]+$/, "")}\\files`;
      return null;
    },
    [chatWsMeta]
  );

  const handleStartPrompt = async (trimmed: string, attachments?: string[]) => {
    setRouteError(null);
    if (!isTauriRuntime()) {
      pushToast({
        tone: "info",
        title: "Desktop backend disconnected",
        description: "Launch inside the desktop app to execute prompts against the Alpha engine.",
      });
      return;
    }

    if (trimmed.startsWith("/")) {
      const outcome = await daemon.runSlash(trimmed, activeProjectId);
      if (outcome) {
        if (!outcome.ok) {
          pushToast({
            tone: "error",
            title: outcome.title || "Command failed",
            description: outcome.message,
          });
        }
        return;
      }
    }

    const wantsSwarm = Boolean(activeChatModel?.alpha_swarm ?? perms.alphaSwarmSelected);
    if (wantsSwarm) {
      const sid = daemon.activeDaemonSessionId || activeConversationId || "default";
      try {
        await perms.startSwarmRun({
          sessionId: sid,
          workspaceId: activeProjectId,
          workingDir: activeProject?.path ?? null,
          prompt: trimmed,
          maxParallel: 2,
        });
        pushToast({
          tone: "success",
          title: "Alpha Swarm started",
          description: "Coordinating connected agents for this chat.",
        });
      } catch (err) {
        pushToast({
          tone: "error",
          title: "Alpha Swarm could not start",
          description: String(err),
        });
      }
      return;
    }

    if (daemon.activeDaemonSessionId) {
      const routeOk = await applyChatRouteBeforeSend(`daemon:${daemon.activeDaemonSessionId}`);
      if (!routeOk) return;
      const cwd = await resolveEffectiveWorkingDir(daemon.activeDaemonSessionId, activeChatTitle);
      if (daemon.snapshot?.is_processing) {
        await daemon.softInterrupt(trimmed);
      } else {
        await daemon.sendDaemonMessage({
          content: trimmed,
          workingDir: cwd,
        });
      }
      return;
    }

    const draftModel = chatModels.getChatModel(DRAFT_CHAT_KEY);
    const seedTitle = trimmed.slice(0, 48).trim() || "New Conversation";
    const attachedId = await daemon.attachSession({
      workingDir: null,
      autoStart: true,
    });
    if (attachedId) {
      const meta = await alphaIpc.cwEnsureWorkspace(attachedId, seedTitle, null).catch(() => null);
      if (meta) setChatWsMeta(meta);
      const cwd = meta?.linked_workspace_path
        ? meta.linked_workspace_path
        : meta?.folder_path
          ? `${meta.folder_path.replace(/[\\/]+$/, "")}\\files`
          : null;
      if (draftModel) {
        await chatModels.bindDraftToChat(`daemon:${attachedId}`, draftModel);
      }
      const routeOk = await applyChatRouteBeforeSend(`daemon:${attachedId}`);
      if (!routeOk) return;
      await daemon.sendDaemonMessage({
        content: trimmed,
        workingDir: cwd,
      });
      return;
    }

    try {
      let convId = activeConversationId;
      if (!convId) {
        const chosenProvider = draftModel?.provider || settings?.default_provider || null;
        const chosenModel = draftModel?.model || settings?.default_model || null;
        const created = await createNewChat({
          projectId: activeProjectId,
          providerId: chosenProvider,
          modelId: chosenModel,
        });
        if (!created) return;
        convId = created.id;
        if (draftModel) {
          await chatModels.bindDraftToChat(`local:${convId}`, draftModel);
        }
      }
      const perChat = chatModels.getChatModel(`local:${convId}`) ?? draftModel;
      const rec = await alphaIpc.startExecution({
        session_id: convId,
        prompt: trimmed,
        project_id: activeProjectId,
        provider_id: perChat?.provider || settings?.default_provider || null,
        model: perChat?.model || settings?.default_model || null,
        mode: "chat",
        attachments,
      });
      upsertExecution(rec);
      await loadConversationMessages(convId);
    } catch (err) {
      setRouteError(String(err));
    }
  };

  const handleQuickAction = async (action: QuickActionDef) => {
    if (action.openTab) {
      openRightTab(action.openTab);
    }
    if (isTauriRuntime() && (daemon.activeDaemonSessionId || daemon.daemonReady)) {
      await handleStartPrompt(action.prompt);
    } else {
      setComposerPrefill(action.prompt);
    }
  };

  const handleStop = async () => {
    void alphaIpc.terminalStopAll().catch(() => {});
    if (usingDaemon) {
      await daemon.cancelGeneration();
      return;
    }
    if (activeExecution) {
      try {
        const updated = await alphaIpc.cancelExecution(activeExecution.id);
        upsertExecution(updated);
      } catch (err) {
        pushToast({ tone: "error", title: "Stop failed", description: String(err) });
      }
    }
  };

  const changedCount = chatFileChanges.length;
  const visibleError = routeError || daemon.lastError;

  return (
    <main className="relative z-10 flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-canvas)]">
      {/* Focused Continuous Conversation Stream */}
      <div className="flex-1 overflow-y-auto overflow-x-hidden px-5 py-6 md:px-10">
        {perms.swarmRuns.length > 0 && (
          <div className="mx-auto mb-5 max-w-[780px] space-y-2.5">
            {perms.swarmRuns.slice(0, 2).map((run) => (
              <CompactSwarmInspector
                key={run.run_id}
                run={run}
                onCancel={(id) => void perms.cancelSwarmRun(id)}
                onOpenAccess={() => openRightTab("timeline")}
              />
            ))}
          </div>
        )}

        {displayMessages.length === 0 && !isRunning && perms.swarmRuns.length === 0 ? (
          <motion.div
            initial={reduced ? false : { opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="mx-auto flex min-h-full max-w-[780px] flex-col justify-center py-8"
          >
            <h1 className="type-display text-[clamp(30px,3.6vw,44px)] tracking-[-0.035em]">
              What are we <span className="text-[var(--accent)]">building?</span>
            </h1>
            <p className="mt-2 max-w-[52ch] text-[14px] leading-[1.6] text-[var(--text-secondary)]">
              Ask a question, edit files, run commands, or switch models per chat directly from the prompt bar below.
            </p>

            <div className="mt-8 grid grid-cols-1 gap-3 sm:grid-cols-3">
              {SUGGESTIONS.map((action) => (
                <button
                  key={action.id}
                  type="button"
                  onClick={() => void handleQuickAction(action)}
                  className="group flex flex-col justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-left shadow-[0_1px_2px_rgba(17,17,17,0.03)] transition-all hover:border-[var(--accent)] hover:shadow-sm cursor-pointer"
                >
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10.5px] font-semibold text-[var(--text-secondary)]">
                      {action.index}
                    </span>
                    <ArrowUpRight className="h-3.5 w-3.5 text-[var(--text-secondary)] transition-transform duration-150 group-hover:-translate-y-0.5 group-hover:translate-x-0.5 group-hover:text-[var(--accent)]" />
                  </div>
                  <div>
                    <div className="text-[13.5px] font-semibold text-[var(--text-primary)] group-hover:text-[var(--accent)]">
                      {action.title}
                    </div>
                    <div className="mt-1 text-[12px] leading-snug text-[var(--text-secondary)]">
                      {action.subtitle}
                    </div>
                  </div>
                </button>
              ))}
            </div>

            {visibleError && (
              <div className="mt-6">
                <ProviderErrorCard error={visibleError} />
              </div>
            )}
          </motion.div>
        ) : (
          <div className="mx-auto max-w-[780px] space-y-5 py-1">
            {(usingDaemon || chatWsMeta) && (
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                <div className="flex min-w-0 items-center gap-1.5">
                  {chatWsMeta && (
                    <button
                      type="button"
                      onClick={() => openRightTab("files")}
                      title={chatWsMeta.folder_path}
                      className="inline-flex max-w-[240px] items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:border-[var(--accent)] hover:text-[var(--accent)] cursor-pointer"
                    >
                      <FolderOpen className="h-3 w-3 shrink-0" />
                      <span className="truncate">
                        {chatWsMeta.linked_workspace_path
                          ? `Linked · ${chatWsMeta.linked_workspace_path.split(/[\\/]/).pop()}`
                          : `Isolated · Chat ${String(chatWsMeta.seq).padStart(3, "0")}`}
                      </span>
                    </button>
                  )}
                  {chatWsMeta && (
                    <button
                      type="button"
                      onClick={() => openRightTab("memory")}
                      className="inline-flex items-center gap-1 rounded-full border border-transparent px-2.5 py-1 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--accent)] cursor-pointer"
                    >
                      <Brain className="h-3 w-3" />
                      <span>Memory</span>
                    </button>
                  )}
                  {chatWsMeta && isTauriRuntime() && (chatWsMeta.linked_workspace_path || activeProject?.path) && (
                    <button
                      type="button"
                      onClick={async () => {
                        const targetPath = chatWsMeta.linked_workspace_path ? null : activeProject?.path ?? null;
                        const updated = await alphaIpc
                          .cwLinkProject(activeConversationIdOnly, targetPath)
                          .catch((err) => {
                            pushToast({ tone: "error", title: "Could not update workspace link", description: String(err) });
                            return null;
                          });
                        if (updated) {
                          setChatWsMeta(updated);
                          window.dispatchEvent(new CustomEvent("alpha-chat-workspace-changed"));
                          pushToast({
                            tone: "success",
                            title: targetPath ? "Linked project folder" : "Switched to isolated workspace",
                            description: targetPath ?? updated.folder_path,
                          });
                        }
                      }}
                      title={
                        chatWsMeta.linked_workspace_path
                          ? "Unlink shared Git repository (never deletes external repo)"
                          : `Link "${activeProject?.name ?? "project"}" to this chat`
                      }
                      className="inline-flex items-center gap-1 rounded-full border border-transparent px-2.5 py-1 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--accent)] cursor-pointer"
                    >
                      {chatWsMeta.linked_workspace_path ? (
                        <>
                          <Unlink2 className="h-3 w-3" />
                          <span>Unlink</span>
                        </>
                      ) : (
                        <>
                          <Link2 className="h-3 w-3" />
                          <span>Link project</span>
                        </>
                      )}
                    </button>
                  )}
                </div>

                {usingDaemon && (
                  <div className="flex flex-wrap items-center justify-end gap-1">
                    <button
                      type="button"
                      onClick={() => void daemon.forkActive()}
                      className="btn-tertiary btn-sm rounded-full text-[11.5px]"
                    >
                      <GitFork className="h-3 w-3" /> Fork
                    </button>
                    <button
                      type="button"
                      disabled={compacting}
                      onClick={() => void handleCompact()}
                      className="btn-tertiary btn-sm rounded-full text-[11.5px]"
                    >
                      <Minimize2 className="h-3 w-3" /> Compact
                    </button>
                    {daemon.canUndoRewind && (
                      <button
                        type="button"
                        onClick={() => void daemon.undoRewind()}
                        className="btn-tertiary btn-sm rounded-full text-[11.5px]"
                      >
                        <Undo2 className="h-3 w-3" /> Undo Rewind
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}

            {(compacting || compactedNotice) && (
              <div className="flex items-center gap-2 border-l-2 border-[var(--accent)] py-1 pl-3 font-mono text-[11.5px] text-[var(--text-secondary)]">
                <CircleDashed
                  className={cn(
                    "h-3.5 w-3.5 shrink-0",
                    compacting && "animate-spin text-[var(--accent)]"
                  )}
                />
                <span>
                  {compacting
                    ? "Compacting conversation context…"
                    : "Context compacted · Continuing task"}
                </span>
              </div>
            )}

            {displayMessages.map((msg, idx) => {
              const isUser = msg.role === "user";
              const isSystem = msg.role === "system";
              const isLast = idx === displayMessages.length - 1;
              const timeLabel = formatMessageTime(msg.timestamp);

              if (isUser) {
                return (
                  <motion.div
                    key={msg.id}
                    initial={reduced ? false : { opacity: 0, y: 5 }}
                    animate={{ opacity: 1, y: 0 }}
                    transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
                    className="group flex flex-col items-end"
                  >
                    <div className="max-w-[78%] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-2.5 text-[14px] leading-[1.6] text-[var(--text-primary)] shadow-[0_1px_2px_rgba(17,17,17,0.04)] whitespace-pre-wrap break-words">
                      {msg.content}
                    </div>
                    <div className="mt-1 flex items-center gap-2.5 opacity-0 transition-opacity group-hover:opacity-100">
                      {timeLabel && (
                        <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                          {timeLabel}
                        </span>
                      )}
                      {usingDaemon && (
                        <button
                          type="button"
                          onClick={() => void daemon.rewindTo(idx)}
                          title="Rewind session to this message"
                          className="inline-flex items-center gap-1 font-mono text-[10.5px] text-[var(--text-secondary)] hover:text-[var(--accent)] cursor-pointer"
                        >
                          <RotateCcw className="h-3 w-3" /> Rewind
                        </button>
                      )}
                    </div>
                  </motion.div>
                );
              }

              if (isSystem) {
                // Render provider/API errors cleanly without dumping raw JSON walls
                if (/api error|http \d{3}|model_not_supported/i.test(msg.content)) {
                  return <ProviderErrorCard key={msg.id} error={msg.content} />;
                }
                return (
                  <div
                    key={msg.id}
                    className="border-l-2 border-[var(--border-subtle)] pl-3 font-mono text-[11.5px] text-[var(--text-secondary)]"
                  >
                    {msg.content}
                  </div>
                );
              }

              const hasActivity = Boolean(
                (msg.tools && msg.tools.length > 0) || (msg.reasoning && msg.reasoning.trim())
              );

              return (
                <motion.div
                  key={msg.id}
                  initial={reduced ? false : { opacity: 0, y: 5 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                  className="max-w-full"
                >
                  {hasActivity && (
                    <ExecutionActivity
                      reasoning={msg.reasoning}
                      reasoningDone={msg.reasoningDone}
                      tools={msg.tools}
                      isRunning={isRunning && isLast}
                      elapsedLabel={
                        isRunning && isLast && runStartedAt
                          ? formatElapsed(runStartedAt, nowTick)
                          : isLast
                            ? lastElapsedLabel
                            : undefined
                      }
                      changedFilesCount={isLast ? changedCount : 0}
                      onOpenFile={openFileInEditor}
                      onCancel={isRunning && isLast ? () => void handleStop() : undefined}
                      defaultExpanded={isRunning && isLast}
                    />
                  )}

                  {msg.content && (
                    <div className="text-[var(--text-primary)]">
                      <MarkdownContent
                        content={msg.content}
                        projectId={activeProjectId}
                        onOpenFile={openFileInEditor}
                        onOpenSnippet={openSnippetInEditor}
                        onNotify={(tone, title, description) =>
                          pushToast({ tone, title, description })
                        }
                      />
                    </div>
                  )}
                </motion.div>
              );
            })}

            {!usingDaemon && activeExecution && activeExecution.output_text && isRunning && (
              <div className="max-w-full">
                <ExecutionActivity
                  isRunning
                  elapsedLabel={runStartedAt ? formatElapsed(runStartedAt, nowTick) : undefined}
                  onOpenFile={openFileInEditor}
                  onCancel={() => void handleStop()}
                />
                <div className="text-[var(--text-primary)]">
                  <MarkdownContent
                    content={activeExecution.output_text}
                    projectId={activeProjectId}
                    onOpenFile={openFileInEditor}
                    onOpenSnippet={openSnippetInEditor}
                    onNotify={(tone, title, description) =>
                      pushToast({ tone, title, description })
                    }
                  />
                </div>
              </div>
            )}

            {(isRunning || (usingDaemon && daemon.responseState === "finalizing")) &&
              !(
                displayMessages.length > 0 &&
                displayMessages[displayMessages.length - 1]?.role === "assistant" &&
                (displayMessages[displayMessages.length - 1]?.tools?.length ||
                  displayMessages[displayMessages.length - 1]?.reasoning)
              ) && (
                <div className="flex items-center gap-2 py-1 text-[12.5px] text-[var(--text-secondary)]">
                  <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
                  <span>
                    {daemon.snapshot?.last_status_detail
                      ? daemon.snapshot.last_status_detail
                      : daemon.responseState === "queued"
                        ? "Queued"
                        : daemon.responseState === "starting"
                          ? "Starting"
                          : daemon.responseState === "streaming"
                            ? "Streaming response"
                            : daemon.responseState === "executing_tools"
                              ? "Executing tools"
                              : daemon.responseState === "finalizing"
                                ? "Finalizing response"
                                : "Working"}
                    {runStartedAt ? ` · ${formatElapsed(runStartedAt, nowTick)}` : "…"}
                  </span>
                </div>
              )}

            {!isRunning &&
              usingDaemon &&
              daemon.responseState !== "finalizing" &&
              displayMessages.length > 0 &&
              displayMessages[displayMessages.length - 1]?.role === "user" &&
              !visibleError && (
                <div className="flex items-center justify-between gap-3 border-l-2 border-[var(--border-strong)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[12.5px] text-[var(--text-secondary)]">
                  <div className="min-w-0">
                    <div>
                      Turn completed with no visible assistant text
                      {daemon.snapshot?.model ? ` (${daemon.snapshot.model})` : ""}.
                    </div>
                    {daemon.snapshot?.last_status_detail && (
                      <div className="mt-0.5 break-words font-mono text-[11px] text-[var(--text-secondary)]">
                        {daemon.snapshot.last_status_detail}
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() => void daemon.refreshHistory()}
                    className="btn-tertiary btn-sm shrink-0 text-[11.5px] text-[var(--accent)]"
                  >
                    Refresh
                  </button>
                </div>
              )}

            {changedCount > 0 && chatChangesSnapshot && (
              <FileChangesSummary
                snapshot={chatChangesSnapshot}
                projectId={activeProjectId}
                heading="Conversation changes"
                scopeBadge={chatWsMeta?.linked_workspace_path ? "Linked" : "Isolated"}
                onOpenDiff={openFileDiff}
                onOpenFile={openFileInEditor}
                onRevertFile={handleRevertFile}
                onNotify={(tone, title, description) =>
                  pushToast({ tone, title, description })
                }
              />
            )}

            {visibleError && <ProviderErrorCard error={visibleError} />}

            <div ref={endRef} />
          </div>
        )}
      </div>

      {/* Anchored Harness Composer */}
      <div className="shrink-0 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-5 py-3 md:px-10">
        <div className="mx-auto max-w-[780px]">
          <PromptComposer
            isRunning={isRunning}
            onStartPrompt={handleStartPrompt}
            onStop={handleStop}
          />
        </div>
      </div>
    </main>
  );
}
