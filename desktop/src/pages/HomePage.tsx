import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUpRight, FolderGit2, FolderPlus, Plus } from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { AlphaMark } from "../components/brand/AlphaMark";
import { LatticeLoader } from "../components/react-bits";
import { ExecutionPanel } from "../components/shell/ExecutionPanel";
import { PromptComposer, type ComposerAttachment } from "../components/shell/PromptComposer";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { ExecutionMode } from "../lib/types";
import { isTerminalExecutionStatus } from "../lib/types";
import { formatRelativeTime } from "../lib/utils";

const DRAFT_KEY = "alpha-desktop-prompt-draft";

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
    activeSessionId,
    setActiveSessionId,
    newExecutionSession,
    executions,
    executionSessions,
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
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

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
    if (!selectedModel && settings?.default_model) {
      setSelectedModel(settings.default_model);
    }
    if (!selectedProviderId && settings?.default_provider) {
      setSelectedProviderId(settings.default_provider);
    }
  }, [settings, selectedModel, selectedProviderId]);

  const recentProjects = projects
    .filter((p) => !p.archived)
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.last_activity.localeCompare(a.last_activity))
    .slice(0, 4);

  const runningAgents =
    agents?.agents.filter((a) => a.status === "working" || a.status === "waiting_approval") ?? [];

  const sessionExecutions = useMemo(
    () => executions.filter((e) => e.session_id === activeSessionId),
    [executions, activeSessionId]
  );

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

  const handleSubmit = async () => {
    const trimmed = prompt.trim();
    if (!trimmed || submitting) return;
    setSubmitting(true);
    try {
      const matchedProvider = (settings?.providers ?? []).find((p) =>
        selectedProviderId
          ? p.id === selectedProviderId
          : p.default_model === selectedModel || p.id === selectedModel
      );
      const rec = await alphaIpc.startExecution({
        session_id: activeSessionId,
        prompt: trimmed,
        project_id: selectedProjectId || null,
        provider_id: selectedProviderId ?? matchedProvider?.id ?? (settings?.default_provider || null),
        model: selectedModel || null,
        mode,
        attachments: attachments.map((a) => a.path ?? a.name),
      });
      upsertExecution(rec);
      setPrompt("");
      setAttachments([]);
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

        {/* Conversation Executions Stream (real backend state & events) */}
        <AnimatedContent delay={0.03}>
          {(executionSessions.length > 0 || sessionExecutions.length > 0) && (
            <div className="mt-5 flex flex-wrap items-center justify-between gap-2 text-[11.5px] text-[var(--text-secondary)]">
              <div className="flex flex-wrap items-center gap-1.5">
                {executionSessions.slice(0, 4).map((sess) => {
                  const selected = sess.session_id === activeSessionId;
                  return (
                    <button
                      key={sess.session_id}
                      type="button"
                      onClick={() => setActiveSessionId(sess.session_id)}
                      className={`rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[10.5px] cursor-pointer transition-colors ${
                        selected
                          ? "border-[var(--accent)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      {sess.last_prompt.slice(0, 22)}{sess.active_count > 0 ? " · live" : ""}
                    </button>
                  );
                })}
              </div>
              <button
                type="button"
                onClick={() => newExecutionSession()}
                className="inline-flex items-center gap-1 text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                New conversation
              </button>
            </div>
          )}
          <ExecutionPanel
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
          setSelectedModel(model);
          setSelectedProviderId(providerId ?? null);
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
      />
    </div>
  );
}
