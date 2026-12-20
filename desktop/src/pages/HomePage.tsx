import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUpRight, FolderGit2, FolderPlus, Plus } from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { AlphaMark } from "../components/brand/AlphaMark";
import { ChatHeader, ChatTimeline } from "../components/chat";
import { OrchestrationActivityBar } from "../components/orchestration";
import { LatticeLoader } from "../components/react-bits";
import { PromptComposer, type ComposerAttachment } from "../components/shell/PromptComposer";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type { ExecutionMode, OrchestrationConfig } from "../lib/types";
import { isTerminalExecutionStatus } from "../lib/types";
import { formatRelativeTime } from "../lib/utils";

const DRAFT_KEY = "alpha-desktop-prompt-draft";
const DEFAULT_ORCH_CONFIG: OrchestrationConfig = {
  orchestrator_provider_id: null,
  orchestrator_model_id: null,
  assignment_mode: "single",
  preset: "standard",
  disabled_agent_ids: [],
  favorite_models: [],
  recent_models: [],
  conversation_models: {},
};

const SUGGESTED_ACTIONS = [
  {
    id: "code",
    index: "01",
    label: "Code a project",
    detail: "Plan architecture, write clean changes, and verify with tests",
    mode: "assist" as ExecutionMode,
    prompt:
      "Plan and implement the requested feature in this workspace. Keep changes minimal, explain key decisions briefly, and verify with tests.",
  },
  {
    id: "desktop",
    index: "02",
    label: "Control my desktop",
    detail: "Open ALPHA VISION to inspect, plan a dry run, or guide actions safely",
    mode: "review" as ExecutionMode,
    prompt:
      "Inspect my active desktop window using ALPHA VISION in Dry Run mode, explain what is visible, and ask before performing any action.",
  },
  {
    id: "research",
    index: "03",
    label: "Research something",
    detail: "Investigate code, architecture, logs, or design trade-offs thoroughly",
    mode: "review" as ExecutionMode,
    prompt:
      "Research this topic using the workspace files and produce a clear, grounded summary with concrete evidence and trade-offs.",
  },
  {
    id: "workflow",
    index: "04",
    label: "Automate a workflow",
    detail: "Chain safe repeatable steps across code, checks, and desktop tools",
    mode: "review" as ExecutionMode,
    prompt:
      "Design and execute a safe repeatable workflow for this task, pausing for approval before any destructive or external action.",
  },
];

function greetingForHour(): string {
  const h = new Date().getHours();
  if (h < 12) return "Good morning";
  if (h < 18) return "Good afternoon";
  return "Good evening";
}

export default function HomePage() {
  const {
    projects,
    openProject,
    setRoute,
    requestProjectsModal,
    agents,
    settings,
    composerPrefill,
    setComposerPrefill,
    activeTaskId,
    setActiveTaskId,
    conversations,
    activeConversationId,
    activeConversation,
    activeMessages,
    activeMessagesLoading,
    createNewChat,
    selectConversation,
    refreshConversations,
    loadConversationMessages,
    setProviderModel,
    executions,
    activeExecution,
    upsertExecution,
    refreshExecutions,
    setSelectedExecutionId,
    refreshActivity,
    pushToast,
  } = useAppStore();

  const [prompt, setPrompt] = useState<string>(() => {
    try {
      return window.localStorage.getItem(DRAFT_KEY) ?? "";
    } catch {
      return "";
    }
  });
  const [selectedProjectId, setSelectedProjectId] = useState("");
  const [selectedProviderId, setSelectedProviderId] = useState<string | null>(null);
  const [selectedModel, setSelectedModel] = useState("");
  const [mode, setMode] = useState<ExecutionMode>("assist");
  const [attachments, setAttachments] = useState<ComposerAttachment[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [orchConfig, setOrchConfig] = useState<OrchestrationConfig>(DEFAULT_ORCH_CONFIG);
  const [multiAgentEnabled, setMultiAgentEnabled] = useState(false);
  const [openOrchNonce, setOpenOrchNonce] = useState(0);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let mounted = true;
    void alphaIpc
      .getOrchestrationConfig()
      .then((cfg) => {
        if (mounted) setOrchConfig(cfg);
      })
      .catch(() => {});
    return () => {
      mounted = false;
    };
  }, []);

  // Restore per-conversation model binding when switching chats.
  useEffect(() => {
    if (!activeConversationId) return;
    const binding = orchConfig.conversation_models?.[activeConversationId];
    if (binding && binding.provider_id && binding.model_id) {
      setSelectedProviderId(binding.provider_id);
      setSelectedModel(binding.model_id);
    }
  }, [activeConversationId, orchConfig.conversation_models]);

  useEffect(() => {
    try {
      if (prompt) window.localStorage.setItem(DRAFT_KEY, prompt);
      else window.localStorage.removeItem(DRAFT_KEY);
    } catch {
      // ignore
    }
  }, [prompt]);

  useEffect(() => {
    if (composerPrefill) {
      setPrompt(composerPrefill);
      setComposerPrefill("");
      textareaRef.current?.focus();
    }
  }, [composerPrefill, setComposerPrefill]);

  useEffect(() => {
    const active = projects.find((p) => !p.archived);
    if (!selectedProjectId && active) setSelectedProjectId(active.id);
  }, [projects, selectedProjectId]);

  useEffect(() => {
    if (!settings) return;
    const pid = selectedProviderId || settings.default_provider || "";
    if (!pid) return;
    if (!selectedProviderId) {
      setSelectedProviderId(pid);
    }
    if (!selectedModel) {
      const entry = settings.providers.find((p) => p.id === pid);
      const savedForProvider =
        entry?.selected_model ||
        settings.provider_selected_models?.[pid] ||
        entry?.default_model ||
        "";
      if (savedForProvider) {
        setSelectedModel(savedForProvider);
      }
    }
  }, [settings, selectedModel, selectedProviderId]);

  const recentProjects = projects
    .filter((p) => !p.archived)
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.last_activity.localeCompare(a.last_activity))
    .slice(0, 4);

  const runningAgents =
    agents?.agents.filter((a) => a.status === "working" || a.status === "waiting_approval") ?? [];

  const sessionExecutions = useMemo(
    () =>
      activeConversationId
        ? executions.filter((e) => e.session_id === activeConversationId)
        : [],
    [executions, activeConversationId]
  );

  // Messages persisted in SQLite whose execution_id is not currently in the live executions slice.
  const orphanMessages = useMemo(() => {
    if (!activeConversationId) return [];
    const liveIds = new Set(sessionExecutions.map((e) => e.id));
    return activeMessages.filter(
      (m) =>
        m.conversation_id === activeConversationId &&
        (!m.execution_id || !liveIds.has(m.execution_id))
    );
  }, [activeMessages, activeConversationId, sessionExecutions]);

  const handleSuggestionClick = (qa: (typeof SUGGESTED_ACTIONS)[number]) => {
    setMode(qa.mode);
    setPrompt(qa.prompt);
    textareaRef.current?.focus();
    if (qa.id === "desktop") {
      pushToast({
        title: "Desktop workflow loaded",
        description: "Open Desktop (Ctrl+Shift+Space command bar) to run Guide, Dry Run, or Act safely.",
        tone: "info",
      });
    }
  };

  const handleNewChat = async () => {
    const conv = await createNewChat({
      projectId: selectedProjectId || null,
      providerId: selectedProviderId ?? settings?.default_provider ?? null,
      modelId: selectedModel || null,
    });
    setPrompt("");
    setAttachments([]);
    setSubmitting(false);
    try {
      window.localStorage.removeItem(DRAFT_KEY);
    } catch {
      // ignore
    }
    if (conv) {
      textareaRef.current?.focus();
    }
  };

  const handleSubmit = async () => {
    const trimmed = prompt.trim();
    if (!trimmed || submitting) return;
    setSubmitting(true);
    try {
      // Strict provider isolation: never match another provider's default_model.
      const providerId = selectedProviderId ?? (settings?.default_provider || null);
      let convId = activeConversationId;
      if (!convId) {
        const created = await createNewChat({
          projectId: selectedProjectId || null,
          providerId,
          modelId: selectedModel || null,
        });
        if (!created) {
          setSubmitting(false);
          return;
        }
        convId = created.id;
      }
      const rec = await alphaIpc.startExecution({
        session_id: convId,
        prompt: trimmed,
        project_id: selectedProjectId || null,
        provider_id: providerId,
        model: selectedModel || null,
        mode,
        multi_agent: multiAgentEnabled,
        attachments: attachments.map((a) => a.path ?? a.name),
      });
      upsertExecution(rec);
      if (isTauriRuntime() && providerId && selectedModel) {
        void alphaIpc
          .setConversationModel(
            convId,
            providerId,
            selectedModel,
            multiAgentEnabled ? orchConfig.orchestrator_provider_id : null,
            multiAgentEnabled ? orchConfig.orchestrator_model_id : null
          )
          .then((saved) => setOrchConfig(saved))
          .catch(() => {});
      }
      setPrompt("");
      setAttachments([]);
      void refreshConversations();
      void loadConversationMessages(convId);
      if (rec.deduplicated) {
        pushToast({
          title: "Duplicate submission suppressed",
          description: `Tracking existing execution ${rec.id}.`,
          tone: "info",
        });
      } else if (rec.status === "FAILED") {
        setActiveTaskId(null);
        pushToast({
          title: "Execution could not start",
          description: rec.error_message ?? "Initialization failed.",
          tone: "error",
        });
      } else {
        pushToast({
          title: "Execution started",
          description: `${rec.id} · ${rec.stage_label}`,
          tone: "success",
        });
      }
      void refreshActivity();
    } catch (err) {
      pushToast({ title: "Could not submit prompt", description: String(err), tone: "error" });
    } finally {
      setSubmitting(false);
    }
  };

  const handleStop = async (targetId?: string) => {
    const execId = targetId ?? activeExecution?.id ?? activeTaskId;
    if (!execId) {
      setSubmitting(false);
      setActiveTaskId(null);
      return;
    }
    try {
      const rec = await alphaIpc.cancelExecution(execId);
      upsertExecution(rec);
      if (isTerminalExecutionStatus(rec.status)) {
        setActiveTaskId(null);
      }
      pushToast({
        title: rec.status === "CANCELLED" ? "Execution cancelled" : `Execution ${rec.status}`,
        description: rec.error_message ?? rec.stage_label,
        tone: rec.status === "CANCELLED" ? "info" : "warning",
      });
      await refreshExecutions();
      void refreshActivity();
    } catch (err) {
      // Never trap the Stop button on a stale/missing ID: resync with backend truth.
      setActiveTaskId(null);
      await refreshExecutions();
      pushToast({ title: "Failed to stop execution", description: String(err), tone: "error" });
    }
  };

  const handleRetry = async (execId: string) => {
    try {
      const rec = await alphaIpc.retryExecution(execId);
      upsertExecution(rec);
      pushToast({ title: "Retrying prompt", description: rec.id, tone: "info" });
    } catch (err) {
      pushToast({ title: "Retry failed", description: String(err), tone: "error" });
    }
  };

  const handleContinue = async (execId: string) => {
    try {
      const rec = await alphaIpc.continueExecution(execId);
      upsertExecution(rec);
      pushToast({ title: "Continuing execution", description: rec.id, tone: "info" });
    } catch (err) {
      pushToast({ title: "Continue failed", description: String(err), tone: "error" });
    }
  };

  const handleViewActivity = (execId: string) => {
    setSelectedExecutionId(execId);
    setRoute("activity");
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Dedicated Scrollable Editorial Canvas (never occluded by composer) */}
      <div className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        <div className="mx-auto flex min-h-full w-full max-w-[820px] flex-col justify-center px-6 pt-4 pb-3 md:px-10 md:pt-6">
        <AnimatedContent>
          <div className="mb-3.5 flex items-center gap-3">
            <AlphaMark size={20} />
            <span className="type-eyebrow">ALPHA CODE · {greetingForHour()}</span>
          </div>

          <h1 className="type-display max-w-[24ch]">
            What would you like to accomplish?
          </h1>

          <p className="mt-3 max-w-[56ch] text-[14.5px] leading-[1.52] text-[var(--text-secondary)]">
            Code a project, guide or control your desktop, research a question, or automate a workflow — ALPHA chooses the right steps automatically.
          </p>

          {(submitting || runningAgents.length > 0) && (
            <div className="mt-6 inline-flex items-center">
              <LatticeLoader
                status="working"
                label={
                  submitting
                    ? "Dispatching task"
                    : `${runningAgents.length} agent${runningAgents.length === 1 ? "" : "s"} active`
                }
                pattern="orbit"
                cellSize={4}
                gap={1.5}
                fontSize={12}
                color="var(--text-body)"
                dotColor="var(--accent)"
                showTimer
              />
            </div>
          )}
        </AnimatedContent>

        {/* Conversation Header + Active Orchestration Bar + Timeline */}
        <AnimatedContent delay={0.03}>
          <ChatHeader
            conversations={conversations}
            activeConversation={activeConversation}
            activeConversationId={activeConversationId}
            selectedProviderId={selectedProviderId}
            selectedModel={selectedModel}
            multiAgentEnabled={multiAgentEnabled}
            orchestratorModel={orchConfig.orchestrator_model_id}
            activeExecution={activeExecution}
            onSelectConversation={(id) => void selectConversation(id)}
            onNewChat={() => void handleNewChat()}
            onOpenOrchestration={() => setOpenOrchNonce((n) => n + 1)}
          />
          <div className="mt-2.5">
            <OrchestrationActivityBar
              config={orchConfig}
              multiAgentEnabled={multiAgentEnabled}
              executions={sessionExecutions}
              onStop={(id) => void handleStop(id)}
              onOpenOrchestration={() => setOpenOrchNonce((n) => n + 1)}
            />
          </div>
          <ChatTimeline
            conversationId={activeConversationId}
            loading={activeMessagesLoading}
            orphanMessages={orphanMessages}
            executions={sessionExecutions}
            onStop={(id) => void handleStop(id)}
            onRetry={(id) => void handleRetry(id)}
            onContinue={(id) => void handleContinue(id)}
            onViewActivity={handleViewActivity}
          />
        </AnimatedContent>

        {/* Minimal Suggested Actions */}
        <AnimatedContent delay={0.05} className="mt-6">
          <div className="mb-2 flex items-center justify-between">
            <span className="type-eyebrow">Suggestions</span>
          </div>
          <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
            {SUGGESTED_ACTIONS.map((qa) => (
              <button
                key={qa.id}
                type="button"
                onClick={() => handleSuggestionClick(qa)}
                className="group flex w-full items-center justify-between gap-4 py-2.5 text-left transition-colors hover:bg-[var(--bg-surface)] px-2 -mx-2 rounded-[var(--radius-sm)] active:scale-[0.998] cursor-pointer"
              >
                <span className="flex min-w-0 items-baseline gap-4">
                  <span className="font-mono text-[11px] text-[var(--text-tertiary)] shrink-0">
                    {qa.index}
                  </span>
                  <span className="truncate text-[13.5px] font-medium text-[var(--text-primary)]">
                    {qa.label}
                  </span>
                  <span className="hidden truncate text-[12.5px] text-[var(--text-secondary)] sm:inline">
                    {qa.detail}
                  </span>
                </span>
                <ArrowUpRight
                  className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)] transition-transform duration-150 group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-[var(--accent)]"
                  aria-hidden="true"
                />
              </button>
            ))}
          </div>
        </AnimatedContent>

        {/* Recent Workspace Shortcuts */}
        <AnimatedContent delay={0.09} className="mt-5">
          <div className="mb-2 flex items-center justify-between">
            <span className="type-eyebrow">Workspaces</span>
            <button
              type="button"
              onClick={() => setRoute("projects")}
              className="text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
            >
              All projects
            </button>
          </div>

          {recentProjects.length === 0 ? (
            <div className="flex flex-wrap items-center justify-between gap-3 border-y border-[var(--border-subtle)] py-3">
              <span className="flex items-center gap-2.5 text-[13px] text-[var(--text-secondary)]">
                <FolderGit2 className="h-4 w-4 text-[var(--text-tertiary)]" aria-hidden="true" />
                No local repositories added yet.
              </span>
              <div className="flex items-center gap-4">
                <button
                  type="button"
                  onClick={() => requestProjectsModal("import")}
                  className="inline-flex items-center gap-1 text-[12.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
                >
                  <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
                  Import
                </button>
                <button
                  type="button"
                  onClick={() => requestProjectsModal("create")}
                  className="inline-flex items-center gap-1 text-[12.5px] font-medium text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                >
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  Create workspace
                </button>
              </div>
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
              {recentProjects.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => openProject(p.id)}
                  className="group flex w-full items-center justify-between gap-4 py-2.5 px-2 -mx-2 rounded-[var(--radius-sm)] text-left hover:bg-[var(--bg-surface)] transition-colors cursor-pointer"
                >
                  <span className="flex min-w-0 items-center gap-2.5">
                    <FolderGit2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                    <span className="truncate text-[13px] font-medium text-[var(--text-primary)]">{p.name}</span>
                    {p.branch && (
                      <span className="hidden font-mono text-[11px] text-[var(--text-tertiary)] sm:inline">
                        {p.branch}
                      </span>
                    )}
                  </span>
                  <span className="shrink-0 font-mono text-[11px] text-[var(--text-tertiary)]">
                    {formatRelativeTime(p.last_activity)}
                  </span>
                </button>
              ))}
            </div>
          )}
        </AnimatedContent>
        </div>
      </div>

      {/* Dedicated Non-Overlapping Bottom Prompt Composer */}
      <PromptComposer
        prompt={prompt}
        onPromptChange={setPrompt}
        selectedProjectId={selectedProjectId}
        onProjectChange={setSelectedProjectId}
        selectedProviderId={selectedProviderId}
        selectedModel={selectedModel}
        onModelChange={(model, providerId) => {
          const pid = providerId ?? selectedProviderId ?? settings?.default_provider ?? null;
          setSelectedModel(model);
          setSelectedProviderId(pid);
          if (pid && model) {
            void setProviderModel(pid, model).catch(() => {});
            if (isTauriRuntime() && activeConversationId) {
              void alphaIpc
                .setConversationModel(
                  activeConversationId,
                  pid,
                  model,
                  orchConfig.orchestrator_provider_id,
                  orchConfig.orchestrator_model_id
                )
                .then((saved) => setOrchConfig(saved))
                .catch(() => {});
            }
          }
        }}
        mode={mode}
        onModeChange={setMode}
        attachments={attachments}
        onAttachmentsChange={setAttachments}
        submitting={submitting}
        activeTaskId={activeExecution?.id ?? null}
        onSubmit={() => void handleSubmit()}
        onStop={() => void handleStop()}
        textareaRef={textareaRef}
        orchestrationConfig={orchConfig}
        onOrchestrationConfigChange={setOrchConfig}
        multiAgentEnabled={multiAgentEnabled}
        onMultiAgentChange={setMultiAgentEnabled}
        activeExecutions={sessionExecutions}
        onStopExecution={(id) => void handleStop(id)}
        openOrchNonce={openOrchNonce}
      />
    </div>
  );
}
