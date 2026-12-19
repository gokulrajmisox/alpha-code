import { useEffect, useRef, useState } from "react";
import { ArrowUpRight, FolderGit2, FolderPlus, Plus } from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { AlphaMark } from "../components/brand/AlphaMark";
import { LatticeLoader } from "../components/react-bits";
import { PromptComposer, type ComposerAttachment } from "../components/shell/PromptComposer";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { ExecutionMode } from "../lib/types";
import { formatRelativeTime } from "../lib/utils";

const DRAFT_KEY = "alpha-desktop-prompt-draft";

const SUGGESTED_ACTIONS = [
  {
    id: "build",
    index: "01",
    label: "Build a feature",
    detail: "Plan architecture, implement changes, and run verification checks",
    prompt:
      "Plan and implement a new feature in this workspace. Clarify requirements briefly if needed, write minimal clean code, and verify with tests.",
  },
  {
    id: "bug",
    index: "02",
    label: "Isolate and fix a bug",
    detail: "Reproduce failing behavior, apply a minimal patch, add regression test",
    prompt:
      "Reproduce the failing behavior, isolate the root cause, apply a minimal targeted fix, and add a regression test.",
  },
  {
    id: "review",
    index: "03",
    label: "Review recent changes",
    detail: "Audit correctness, edge cases, security boundaries, and readability",
    prompt:
      "Review the recent Git changes for correctness, edge cases, security boundaries, and maintainability. Summarize concrete findings by severity.",
  },
  {
    id: "vision",
    index: "04",
    label: "Launch desktop automation",
    detail: "Safety-gated visual inspection with human approval checkpoints",
    prompt:
      "Observe the active desktop window with ALPHA VISION, report what is currently visible, and pause for human approval before executing any desktop action.",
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
    vision,
    settings,
    composerPrefill,
    setComposerPrefill,
    activeTaskId,
    setActiveTaskId,
    refreshAll,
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
  }, [settings, selectedModel]);

  const recentProjects = projects
    .filter((p) => !p.archived)
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.last_activity.localeCompare(a.last_activity))
    .slice(0, 4);

  const runningAgents =
    agents?.agents.filter((a) => a.status === "working" || a.status === "waiting_approval") ?? [];

  const handleSuggestionClick = (qa: (typeof SUGGESTED_ACTIONS)[number]) => {
    setPrompt(qa.prompt);
    textareaRef.current?.focus();
    if (qa.id === "vision") {
      if (!vision?.reachable) {
        pushToast({
          title: "ALPHA VISION is currently disconnected",
          description: vision?.screen_capture_supported
            ? "Template loaded. Start a Vision session before executing desktop automation."
            : "Template loaded. Live screen capture is unavailable in this environment.",
          tone: "warning",
        });
      } else if (settings?.vision_require_approval) {
        pushToast({
          title: "Approval safeguard active",
          description: "Sensitive desktop actions will pause for human approval.",
          tone: "info",
        });
      }
    }
  };

  const handleSubmit = async () => {
    const trimmed = prompt.trim();
    if (!trimmed || submitting) return;
    setSubmitting(true);
    try {
      const res = await alphaIpc.submitPrompt({
        prompt: trimmed,
        project_id: selectedProjectId || null,
        model: selectedModel || null,
        mode,
        attachments: attachments.map((a) => a.path ?? a.name),
      });
      if (res.accepted) {
        setPrompt("");
        setAttachments([]);
        if (res.task_id) setActiveTaskId(res.task_id);
        pushToast({ title: "Task started", description: res.message, tone: "success" });
        await refreshAll();
        if (selectedProjectId) openProject(selectedProjectId);
        else setRoute("agents");
      } else {
        pushToast({ title: "Could not start task", description: res.message, tone: "warning" });
      }
    } catch (err) {
      pushToast({ title: "Could not submit prompt", description: String(err), tone: "error" });
    } finally {
      setSubmitting(false);
    }
  };

  const handleStop = async () => {
    if (!activeTaskId) {
      setSubmitting(false);
      return;
    }
    try {
      const res = await alphaIpc.stopSubmittedTask(activeTaskId);
      if (res.ok) setActiveTaskId(null);
      pushToast({
        title: res.ok ? "Task stopped" : "Stop unavailable",
        description: res.message,
        tone: res.ok ? "info" : "warning",
      });
      await refreshAll();
    } catch (err) {
      pushToast({ title: "Failed to stop task", description: String(err), tone: "error" });
    }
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
            What would you like to build?
          </h1>

          <p className="mt-3 max-w-[56ch] text-[14.5px] leading-[1.52] text-[var(--text-secondary)]">
            Coordinate local engineering tasks, inspect multi-agent progress, and review changes before anything ships.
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
        selectedModel={selectedModel}
        onModelChange={setSelectedModel}
        mode={mode}
        onModeChange={setMode}
        attachments={attachments}
        onAttachmentsChange={setAttachments}
        submitting={submitting}
        activeTaskId={activeTaskId}
        onSubmit={() => void handleSubmit()}
        onStop={() => void handleStop()}
        textareaRef={textareaRef}
      />
    </div>
  );
}
