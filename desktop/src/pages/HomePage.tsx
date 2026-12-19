import { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  BookOpen,
  Bug,
  Code2,
  Cpu,
  Eye,
  FolderGit2,
  Monitor,
  Paperclip,
  Plus,
  Rocket,
  X,
} from "lucide-react";
import {
  AnimatedContent,
  BlurText,
  ClickSpark,
  CountUp,
  MagnetButton,
  SpotlightCard,
} from "../components/alpha-motion";
import { LatticeLoader } from "../components/react-bits";
import { EmptyState, Panel, ProgressBar, Select, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { ExecutionMode } from "../lib/types";
import { cn, formatRelativeTime, friendlyAgentStatus, friendlyProjectStatus } from "../lib/utils";

const QUICK_ACTIONS = [
  {
    id: "build",
    label: "Build a project",
    hint: "Plan, scaffold, and verify a new app",
    icon: Rocket,
    prompt: "Help me plan and scaffold a new project in this workspace. Ask brief clarifying questions if needed, then build and test it.",
  },
  {
    id: "bug",
    label: "Fix a bug",
    hint: "Reproduce, isolate, and add a test",
    icon: Bug,
    prompt: "Reproduce the failing behavior, identify the root cause, apply a minimal fix, and add a regression test.",
  },
  {
    id: "review",
    label: "Review code",
    hint: "Spot bugs, risks, and edge cases",
    icon: Code2,
    prompt: "Review recent changes for correctness, edge cases, security boundaries, and maintainability.",
  },
  {
    id: "explain",
    label: "Explain a repository",
    hint: "Plain-language architecture summary",
    icon: BookOpen,
    prompt: "Explain how this repository is structured, its main entry points, and how to run and test it.",
  },
  {
    id: "visual-qa",
    label: "Run visual QA",
    hint: "Inspect layout, contrast, and UI states",
    icon: Eye,
    prompt: "Run a visual QA pass covering empty, loading, error, light, and dark states.",
  },
  {
    id: "automate",
    label: "Automate desktop",
    hint: "Safety-gated desktop control",
    icon: Monitor,
    prompt: "Observe the active desktop window and guide me step-by-step before taking any actions.",
  },
];

export default function HomePage() {
  const {
    projects,
    openProject,
    setRoute,
    agents,
    activity,
    overview,
    settings,
    composerPrefill,
    setComposerPrefill,
    refreshAll,
    pushToast,
  } = useAppStore();

  const [prompt, setPrompt] = useState("");
  const [selectedProjectId, setSelectedProjectId] = useState<string>("");
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [mode, setMode] = useState<ExecutionMode>("assist");
  const [attachments, setAttachments] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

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

  const runningAgents = agents?.agents.filter((a) => a.status === "working" || a.status === "waiting_approval") ?? [];
  const recentActivity = activity.slice(0, 5);
  const providerOptions = settings?.providers ?? [];

  const handleSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault();
    const trimmed = prompt.trim();
    if (!trimmed || submitting) return;
    setSubmitting(true);
    try {
      const res = await alphaIpc.submitPrompt({
        prompt: trimmed,
        project_id: selectedProjectId || null,
        model: selectedModel || null,
        mode,
        attachments,
      });
      if (res.accepted) {
        setPrompt("");
        setAttachments([]);
        pushToast({
          title: "Task submitted",
          description: res.message,
          tone: "success",
        });
        await refreshAll();
      } else {
        pushToast({
          title: "Could not start task",
          description: res.message,
          tone: "warning",
        });
      }
    } catch (err) {
      pushToast({
        title: "Could not submit prompt",
        description: String(err),
        tone: "error",
      });
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="mx-auto max-w-5xl px-6 py-10 md:py-14">
      {/* Editorial Hero */}
      <AnimatedContent className="text-center">
        <p className="mb-3 text-[11px] font-medium uppercase tracking-[0.2em] text-[var(--text-tertiary)]">
          ALPHA CODE
        </p>
        <h1 className="text-[34px] md:text-[42px] font-medium leading-[1.12] tracking-[-0.03em] text-[var(--text-primary)]">
          <BlurText text="What are we building today?" />
        </h1>
        {(submitting || runningAgents.length > 0) && (
          <div className="mt-3 inline-flex items-center rounded-full border border-[var(--border)] bg-[var(--bg-elevated)] px-3 py-1">
            <LatticeLoader
              status="working"
              label={
                submitting
                  ? "Submitting task"
                  : `${runningAgents.length} agent${runningAgents.length === 1 ? " is" : "s are"} working`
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

      {/* Large Natural-Language Command Composer */}
      <AnimatedContent delay={0.05} className="mx-auto mt-8 max-w-3xl">
        <form
          onSubmit={handleSubmit}
          className="rounded-[var(--radius-xl)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-3 transition-colors focus-within:border-[var(--accent)]"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          <textarea
            ref={textareaRef}
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            onKeyDown={(e) => {
              if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                void handleSubmit();
              }
            }}
            rows={3}
            placeholder="Describe a feature to build, a bug to fix, or a question about your project…"
            aria-label="Command prompt"
            className="w-full resize-none bg-transparent px-2 pt-1.5 pb-2 text-[14.5px] leading-relaxed text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
          />

          {attachments.length > 0 && (
            <div className="mb-2 flex flex-wrap gap-1.5 px-2">
              {attachments.map((file) => (
                <span
                  key={file}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-elevated)] px-2.5 py-0.5 text-[11.5px] text-[var(--text-secondary)]"
                >
                  <span className="max-w-[200px] truncate">{file}</span>
                  <button
                    type="button"
                    aria-label={`Remove ${file}`}
                    onClick={() => setAttachments((prev) => prev.filter((f) => f !== file))}
                    className="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3 w-3" aria-hidden="true" />
                  </button>
                </span>
              ))}
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5 px-1">
            <div className="flex flex-wrap items-center gap-1.5">
              <input
                ref={fileInputRef}
                type="file"
                multiple
                className="hidden"
                onChange={(e) => {
                  const files = Array.from(e.target.files ?? []).map((f) => f.name);
                  if (files.length > 0) setAttachments((prev) => [...new Set([...prev, ...files])]);
                  e.target.value = "";
                }}
              />
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                aria-label="Attach files"
                title="Attach files"
                className="flex h-8 w-8 items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
              </button>

              <Select
                aria-label="Select project"
                value={selectedProjectId}
                onChange={(e) => setSelectedProjectId(e.target.value)}
                className="h-8 max-w-[165px] text-[12px]"
              >
                <option value="">No project</option>
                {projects
                  .filter((p) => !p.archived)
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
              </Select>

              <Select
                aria-label="Select model"
                value={selectedModel}
                onChange={(e) => setSelectedModel(e.target.value)}
                className="h-8 max-w-[165px] text-[12px]"
              >
                <option value="">Default model</option>
                {providerOptions.map((p) => (
                  <option key={p.id} value={p.default_model || p.id}>
                    {p.name} ({p.default_model || "auto"})
                  </option>
                ))}
              </Select>

              <Select
                aria-label="Execution mode"
                value={mode}
                onChange={(e) => setMode(e.target.value as ExecutionMode)}
                className="h-8 text-[12px]"
              >
                <option value="assist">Assist</option>
                <option value="review">Review first</option>
                <option value="autonomous">Autonomous</option>
              </Select>
            </div>

            <ClickSpark>
              <MagnetButton
                type="submit"
                disabled={submitting || !prompt.trim()}
                aria-label="Submit prompt"
                title="Submit (Ctrl+Enter)"
                className={cn(
                  "inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 text-[12.5px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:bg-[var(--bg-active)] disabled:text-[var(--text-disabled)] disabled:border disabled:border-[var(--border)] disabled:pointer-events-none cursor-pointer"
                )}
              >
                <span>{submitting ? "Sending…" : "Run"}</span>
                <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
              </MagnetButton>
            </ClickSpark>
          </div>
        </form>
      </AnimatedContent>

      {/* Quick Actions */}
      <AnimatedContent delay={0.1} className="mt-8 grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
        {QUICK_ACTIONS.map((qa) => {
          const Icon = qa.icon;
          return (
            <SpotlightCard
              key={qa.id}
              as="button"
              onClick={() => {
                if (qa.id === "automate") {
                  setRoute("vision");
                  return;
                }
                setPrompt(qa.prompt);
                textareaRef.current?.focus();
              }}
              className="group flex items-start gap-3 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-3 text-left transition-colors hover:border-[var(--border-strong)] cursor-pointer"
            >
              <span className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] group-hover:text-[var(--accent)] transition-colors">
                <Icon className="h-4 w-4" aria-hidden="true" />
              </span>
              <span className="min-w-0">
                <span className="block text-[13px] font-medium text-[var(--text-primary)]">
                  {qa.label}
                </span>
                <span className="mt-0.5 block text-[12px] text-[var(--text-secondary)]">
                  {qa.hint}
                </span>
              </span>
            </SpotlightCard>
          );
        })}
      </AnimatedContent>

      {/* Calm Below-the-Fold Grid */}
      <AnimatedContent delay={0.15} className="mt-10 grid grid-cols-1 gap-6 lg:grid-cols-3">
        {/* Recent Projects */}
        <section className="lg:col-span-2 space-y-3" aria-labelledby="recent-projects-heading">
          <div className="flex items-center justify-between">
            <h2 id="recent-projects-heading" className="text-[14px] font-medium text-[var(--text-primary)]">
              Recent projects
            </h2>
            <button
              type="button"
              onClick={() => setRoute("projects")}
              className="text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              View all
            </button>
          </div>

          {recentProjects.length === 0 ? (
            <EmptyState
              icon={<FolderGit2 className="h-4 w-4" aria-hidden="true" />}
              title="No projects added yet"
              description="Import a local repository or start a new project to open the workspace."
              action={
                <button
                  type="button"
                  onClick={() => setRoute("projects")}
                  className="inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] px-3 text-[12.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  Add a project
                </button>
              }
            />
          ) : (
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {recentProjects.map((p) => {
                const st = friendlyProjectStatus(p.status);
                const pct = p.tasks_total > 0 ? Math.round((p.tasks_completed / p.tasks_total) * 100) : 0;
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => openProject(p.id)}
                    className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4 text-left transition-colors hover:border-[var(--border-strong)] cursor-pointer"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <p className="truncate text-[14px] font-medium text-[var(--text-primary)]">{p.name}</p>
                        <p className="mt-0.5 truncate font-mono text-[11.5px] text-[var(--text-tertiary)]">
                          {p.branch ?? "no branch"} · {formatRelativeTime(p.last_activity)}
                        </p>
                      </div>
                      <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                    </div>
                    {p.tasks_total > 0 && (
                      <div className="mt-3 space-y-1">
                        <div className="flex justify-between text-[11px] text-[var(--text-tertiary)]">
                          <span>Progress</span>
                          <span className="font-mono">{pct}%</span>
                        </div>
                        <ProgressBar value={pct} tone={st.tone} />
                      </div>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </section>

        {/* Right column: Running + Recent Activity + Resources */}
        <div className="space-y-4">
          <Panel className="p-4">
            <div className="mb-2.5 flex items-center justify-between">
              <h2 className="text-[13px] font-medium text-[var(--text-primary)]">Running now</h2>
              <button
                type="button"
                onClick={() => setRoute("agents")}
                className="text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                Agents
              </button>
            </div>
            {runningAgents.length === 0 ? (
              <p className="text-[12.5px] text-[var(--text-tertiary)]">
                No active tasks right now. Submit a prompt above to get started.
              </p>
            ) : (
              <ul className="space-y-2">
                {runningAgents.slice(0, 3).map((a) => {
                  const st = friendlyAgentStatus(a.status);
                  return (
                    <li key={a.id} className="rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2.5">
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">{a.label}</span>
                        <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                      </div>
                      {a.assigned_task && (
                        <p className="mt-1 line-clamp-1 text-[11.5px] text-[var(--text-secondary)]">{a.assigned_task}</p>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </Panel>

          <Panel className="p-4">
            <div className="mb-2.5 flex items-center justify-between">
              <h2 className="text-[13px] font-medium text-[var(--text-primary)]">Recent activity</h2>
              <button
                type="button"
                onClick={() => setRoute("activity")}
                className="text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                All
              </button>
            </div>
            {recentActivity.length === 0 ? (
              <p className="text-[12.5px] text-[var(--text-tertiary)]">
                No recent events recorded yet.
              </p>
            ) : (
              <ul className="space-y-2">
                {recentActivity.map((ev) => (
                  <li key={ev.id} className="flex items-start justify-between gap-2 text-[12px]">
                    <span className="truncate text-[var(--text-secondary)]">{ev.title}</span>
                    <span className="shrink-0 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                      {formatRelativeTime(ev.timestamp)}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </Panel>

          <Panel className="p-4">
            <div className="mb-2 flex items-center gap-2">
              <Cpu className="h-3.5 w-3.5 text-[var(--text-tertiary)]" aria-hidden="true" />
              <h2 className="text-[13px] font-medium text-[var(--text-primary)]">Resources</h2>
            </div>
            <div className="grid grid-cols-2 gap-2 text-[12px]">
              <div>
                <p className="text-[var(--text-tertiary)]">Providers ready</p>
                <p className="mt-0.5 font-mono text-[14px] font-medium text-[var(--text-primary)]">
                  <CountUp value={overview?.configured_providers_count ?? 0} />
                </p>
              </div>
              <div>
                <p className="text-[var(--text-tertiary)]">Active daemons</p>
                <p className="mt-0.5 font-mono text-[14px] font-medium text-[var(--text-primary)]">
                  <CountUp value={overview?.active_servers.filter((s) => s.alive).length ?? 0} />
                </p>
              </div>
              {overview?.available_memory_gb != null && (
                <div className="col-span-2 pt-1 text-[11.5px] text-[var(--text-secondary)]">
                  Memory available: {overview.available_memory_gb.toFixed(1)} GB
                  {overview.total_memory_gb != null ? ` / ${overview.total_memory_gb.toFixed(1)} GB` : ""}
                </div>
              )}
            </div>
          </Panel>
        </div>
      </AnimatedContent>
    </div>
  );
}
