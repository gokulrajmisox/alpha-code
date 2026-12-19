import { useCallback, useEffect, useState } from "react";
import { motion, useReducedMotion } from "framer-motion";
import {
  Bot,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  FileCode2,
  FolderGit2,
  FolderOpen,
  GitBranch,
  Play,
  RefreshCw,
  Terminal,
  XCircle,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { FuseButton, LatticeLoader } from "../components/react-bits";
import { Button, EmptyState, Input, Skeleton, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { FileEntry, FileReadResult, TestRunResult, WorkspaceSnapshot } from "../lib/types";
import { cn, formatBytes, friendlyAgentStatus } from "../lib/utils";

type WorkspaceTab = "overview" | "files" | "git" | "tests" | "conversations" | "preview";

export default function WorkspacePage() {
  const { activeProjectId, projects, executions, setRoute, agents, pushToast, refreshActivity, refreshProjects } =
    useAppStore();
  const reduced = useReducedMotion();
  const project = projects.find((p) => p.id === activeProjectId) ?? null;

  const [tab, setTab] = useState<WorkspaceTab>("overview");
  const [snap, setSnap] = useState<WorkspaceSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [selectedFile, setSelectedFile] = useState<FileReadResult | null>(null);
  const [fileLoading, setFileLoading] = useState(false);
  const [expandedDirs, setExpandedDirs] = useState<Record<string, FileEntry[]>>({});
  const [openDirs, setOpenDirs] = useState<Record<string, boolean>>({});

  const [testCmd, setTestCmd] = useState("");
  const [testResult, setTestResult] = useState<TestRunResult | null>(null);
  const [testing, setTesting] = useState(false);

  const [terminalOpen, setTerminalOpen] = useState(false);
  const [termInput, setTermInput] = useState("");
  const [termHistory, setTermHistory] = useState<TestRunResult[]>([]);
  const [termBusy, setTermBusy] = useState(false);
  const [archiving, setArchiving] = useState(false);

  const loadSnapshot = useCallback(async () => {
    if (!project) return;
    setLoading(true);
    try {
      const s = await alphaIpc.getWorkspaceSnapshot(project.id);
      setSnap(s);
    } catch (e) {
      pushToast({ title: "Could not load workspace", description: String(e), tone: "error" });
    } finally {
      setLoading(false);
    }
  }, [project, pushToast]);

  useEffect(() => {
    setSelectedFile(null);
    setTestResult(null);
    setExpandedDirs({});
    setOpenDirs({});
    void loadSnapshot();
  }, [loadSnapshot]);

  const toggleDir = async (dirPath: string) => {
    if (!project) return;
    const isOpen = Boolean(openDirs[dirPath]);
    if (isOpen) {
      setOpenDirs((prev) => ({ ...prev, [dirPath]: false }));
      return;
    }
    setOpenDirs((prev) => ({ ...prev, [dirPath]: true }));
    if (!expandedDirs[dirPath]) {
      try {
        const entries = await alphaIpc.listWorkspaceDir(project.id, dirPath);
        setExpandedDirs((prev) => ({ ...prev, [dirPath]: entries }));
      } catch (e) {
        pushToast({ title: "Could not open folder", description: String(e), tone: "error" });
      }
    }
  };

  const openFile = async (relativePath: string) => {
    if (!project) return;
    setFileLoading(true);
    try {
      const f = await alphaIpc.readWorkspaceFile(project.id, relativePath);
      setSelectedFile(f);
      setTab("files");
    } catch (e) {
      pushToast({ title: "Could not open file", description: String(e), tone: "error" });
    } finally {
      setFileLoading(false);
    }
  };

  const runTests = async () => {
    if (!project || testing) return;
    setTesting(true);
    try {
      const res = await alphaIpc.runProjectTests(project.id, testCmd.trim() || undefined);
      setTestResult(res);
      setTab("tests");
      await refreshActivity();
      pushToast({
        title: res.passed ? "Checks passed" : "Checks reported failures",
        description: `${res.command} (${res.duration_ms} ms)`,
        tone: res.passed ? "success" : "warning",
      });
    } catch (e) {
      pushToast({ title: "Could not run checks", description: String(e), tone: "error" });
    } finally {
      setTesting(false);
    }
  };

  const runCommand = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!project || !termInput.trim() || termBusy) return;
    setTermBusy(true);
    try {
      const res = await alphaIpc.runWorkspaceCommand(project.id, termInput.trim());
      setTermHistory((prev) => [res, ...prev.slice(0, 9)]);
      setTermInput("");
      await Promise.all([loadSnapshot(), refreshActivity()]);
    } catch (err) {
      pushToast({ title: "Command failed", description: String(err), tone: "error" });
    } finally {
      setTermBusy(false);
    }
  };

  if (!project) {
    return (
      <div className="mx-auto max-w-[760px] px-6 py-20 md:px-10">
        <EmptyState
          icon={<FolderGit2 className="h-4 w-4" aria-hidden="true" />}
          title="No workspace selected"
          description="Choose a repository from Projects or import a local folder to inspect files, changes, and checks."
          action={
            <Button variant="primary" onClick={() => setRoute("projects")}>
              Go to Projects
            </Button>
          }
        />
      </div>
    );
  }

  const projectAgents = agents?.agents ?? [];

  const renderDirEntries = (entries: FileEntry[], depth: number): React.ReactNode =>
    entries.map((entry) => {
      const isExpanded = Boolean(openDirs[entry.path]);
      return (
        <div key={entry.path}>
          <button
            type="button"
            onClick={() => (entry.is_dir ? void toggleDir(entry.path) : void openFile(entry.path))}
            style={{ paddingLeft: `${8 + depth * 12}px` }}
            className={cn(
              "flex w-full items-center gap-1.5 rounded-[var(--radius-xs)] pr-2 py-1 text-left text-[12px] cursor-pointer hover:bg-[var(--bg-surface)]",
              entry.is_dir ? "text-[var(--text-secondary)]" : "text-[var(--text-primary)]"
            )}
          >
            {entry.is_dir ? (
              isExpanded ? (
                <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
              ) : (
                <ChevronUp className="h-3 w-3 shrink-0 rotate-90 text-[var(--text-tertiary)]" aria-hidden="true" />
              )
            ) : (
              <span className="w-3 shrink-0" aria-hidden="true" />
            )}
            {entry.is_dir ? (
              <FolderOpen className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            ) : (
              <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
            )}
            <span className="truncate font-mono">{entry.name}</span>
          </button>
          {entry.is_dir && isExpanded && expandedDirs[entry.path] && (
            <div>{renderDirEntries(expandedDirs[entry.path], depth + 1)}</div>
          )}
        </div>
      );
    });

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Architectural Header */}
      <div className="shrink-0 border-b border-[var(--border-subtle)] bg-[var(--bg-app)] px-6 pt-7 pb-0 md:px-10">
        <div className="mx-auto max-w-[1140px]">
          <div className="flex flex-wrap items-start justify-between gap-4 pb-5">
            <div className="min-w-0">
              <div className="flex items-center gap-3">
                <h1 className="type-page truncate">{project.name}</h1>
                {snap?.branch && (
                  <span className="inline-flex items-center gap-1 font-mono text-[11.5px] text-[var(--text-secondary)]">
                    <GitBranch className="h-3 w-3 text-[var(--text-tertiary)]" aria-hidden="true" />
                    {snap.branch}
                  </span>
                )}
              </div>
              <p className="mt-1 truncate font-mono text-[11.5px] text-[var(--text-tertiary)]">
                {project.path}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              <Button variant="ghost" size="sm" onClick={() => void loadSnapshot()} disabled={loading}>
                <RefreshCw className={cn("h-3 w-3", loading && "animate-spin")} aria-hidden="true" />
                Refresh
              </Button>
              <Button variant="secondary" size="sm" onClick={() => void runTests()} disabled={testing}>
                <Play className="h-3 w-3" aria-hidden="true" />
                {testing ? "Checking…" : "Run tests"}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  void alphaIpc.launchTerminalInProject(project.id).catch((e) =>
                    pushToast({ title: "Could not open external terminal", description: String(e), tone: "error" })
                  )
                }
              >
                <ExternalLink className="h-3 w-3" aria-hidden="true" />
                Shell
              </Button>
              <FuseButton
                key={`${project.id}-${project.archived}`}
                label={project.archived ? "Restore" : "Archive"}
                undoLabel="Undo"
                doneLabel={project.archived ? "Restored" : "Archived"}
                size="sm"
                fuse="timer"
                commitOn="fuseEnd"
                undoWindow={4000}
                disabled={archiving}
                onCommit={() => {
                  if (archiving) return;
                  setArchiving(true);
                  const nextArchived = !project.archived;
                  void alphaIpc
                    .updateProjectFlags(project.id, { archived: nextArchived })
                    .then(() => refreshProjects())
                    .then(() =>
                      pushToast({
                        title: nextArchived ? "Project archived" : "Project restored",
                        description: project.name,
                        tone: "info",
                      })
                    )
                    .catch((err) =>
                      pushToast({ title: "Could not update project", description: String(err), tone: "error" })
                    )
                    .finally(() => setArchiving(false));
                }}
              />
            </div>
          </div>

          {/* Hairline Tab Strip */}
          <nav aria-label="Workspace sections" className="flex items-center gap-6 overflow-x-auto">
            {(
              [
                { id: "overview", label: "Overview" },
                { id: "conversations", label: `History (${executions.filter((e) => e.project_id === project?.id).length})` },
                { id: "files", label: "Files" },
                { id: "git", label: `Changes (${snap?.git_files.length ?? 0})` },
                { id: "tests", label: "Checks" },
                { id: "preview", label: "README" },
              ] as { id: WorkspaceTab; label: string }[]
            ).map((t) => {
              const active = tab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setTab(t.id)}
                  className={cn(
                    "relative pb-2.5 text-[12.5px] transition-colors whitespace-nowrap cursor-pointer",
                    active
                      ? "font-medium text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {t.label}
                  {active && (
                    <motion.span
                      layoutId="workspace-tab-underline"
                      transition={reduced ? { duration: 0 } : { duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
                      className="absolute inset-x-0 bottom-0 h-[1.5px] bg-[var(--accent)]"
                    />
                  )}
                </button>
              );
            })}
          </nav>
        </div>
      </div>

      {/* Main Scrollable Content */}
      <div className="flex-1 overflow-y-auto px-6 py-7 md:px-10">
        <div className="mx-auto max-w-[1140px]">
          {loading && !snap ? (
            <div className="space-y-3">
              <Skeleton className="h-16 w-full" />
              <Skeleton className="h-44 w-full" />
            </div>
          ) : tab === "overview" ? (
            <AnimatedContent className="grid grid-cols-1 gap-10 lg:grid-cols-[minmax(0,1fr)_300px]">
              <div className="space-y-8">
                {/* Flat hairline metrics band */}
                <div className="grid grid-cols-2 gap-6 border-b border-[var(--border-subtle)] pb-6 sm:grid-cols-4">
                  <div>
                    <p className="type-eyebrow">Changed</p>
                    <p className="mt-1.5 font-mono text-[22px] font-normal text-[var(--text-primary)]">
                      {snap?.git_files.length ?? 0}
                    </p>
                  </div>
                  <div>
                    <p className="type-eyebrow">Branch</p>
                    <p className="mt-1.5 truncate font-mono text-[14px] text-[var(--text-primary)]">
                      {snap?.branch ?? "—"}
                    </p>
                  </div>
                  <div>
                    <p className="type-eyebrow">Stack</p>
                    <p className="mt-1.5 truncate text-[13.5px] text-[var(--text-primary)]">
                      {project.tech_stack.join(", ") || "General"}
                    </p>
                  </div>
                  <div>
                    <p className="type-eyebrow">Last check</p>
                    <p className="mt-1.5 text-[13.5px] text-[var(--text-primary)]">
                      {testResult ? (testResult.passed ? "Passed" : "Failed") : "Not run"}
                    </p>
                  </div>
                </div>

                {/* Files at root ledger */}
                <div>
                  <div className="mb-2 flex items-center justify-between">
                    <h2 className="type-eyebrow">Root directory</h2>
                    <button
                      type="button"
                      onClick={() => setTab("files")}
                      className="text-[12px] text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                    >
                      Browse all
                    </button>
                  </div>
                  <div className="grid grid-cols-1 gap-x-8 sm:grid-cols-2 divide-y divide-[var(--border-subtle)] sm:divide-y-0">
                    {(snap?.top_entries ?? []).slice(0, 14).map((entry) => (
                      <button
                        key={entry.path}
                        type="button"
                        onClick={() => {
                          if (entry.is_dir) {
                            setTab("files");
                            void toggleDir(entry.path);
                          } else {
                            void openFile(entry.path);
                          }
                        }}
                        className={cn(
                          "flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] py-2 text-left text-[12.5px] hover:bg-[var(--bg-surface)] px-1.5 -mx-1.5 rounded-[var(--radius-xs)] cursor-pointer transition-colors",
                          entry.is_dir ? "text-[var(--text-secondary)]" : "text-[var(--text-primary)]"
                        )}
                      >
                        <span className="flex items-center gap-2 min-w-0">
                          {entry.is_dir ? (
                            <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                          ) : (
                            <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
                          )}
                          <span className="truncate font-mono text-[12px]">{entry.name}</span>
                        </span>
                        {!entry.is_dir && (
                          <span className="shrink-0 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                            {formatBytes(entry.size_bytes)}
                          </span>
                        )}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <aside className="space-y-7 lg:border-l lg:border-[var(--border-subtle)] lg:pl-7">
                <div>
                  <h2 className="type-eyebrow mb-3 flex items-center gap-1.5">
                    <Bot className="h-3 w-3" aria-hidden="true" />
                    Global swarm agents
                  </h2>
                  {projectAgents.length === 0 ? (
                    <p className="text-[12.5px] text-[var(--text-tertiary)]">No agents attached.</p>
                  ) : (
                    <ul className="divide-y divide-[var(--border-subtle)]">
                      {projectAgents.slice(0, 4).map((a) => {
                        const st = friendlyAgentStatus(a.status);
                        return (
                          <li key={a.id} className="flex items-center justify-between gap-2 py-2.5">
                            <span className="truncate text-[12.5px] text-[var(--text-primary)]">{a.label}</span>
                            <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </div>

                <div className="border-t border-[var(--border-subtle)] pt-5">
                  <h2 className="type-eyebrow mb-3">Recent commits</h2>
                  {(snap?.recent_commits ?? []).length === 0 ? (
                    <p className="text-[12.5px] text-[var(--text-tertiary)]">No Git commits found.</p>
                  ) : (
                    <ul className="divide-y divide-[var(--border-subtle)]">
                      {snap?.recent_commits.slice(0, 5).map((c) => (
                        <li key={c.hash} className="py-2.5 text-[12px]">
                          <p className="truncate text-[var(--text-primary)]">{c.summary}</p>
                          <p className="mt-0.5 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                            {c.hash} · {c.relative_date}
                          </p>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              </aside>
            </AnimatedContent>
          ) : tab === "files" ? (
            <AnimatedContent className="grid grid-cols-1 gap-6 lg:grid-cols-[260px_minmax(0,1fr)]">
              <div className="lg:border-r lg:border-[var(--border-subtle)] lg:pr-4">
                <h2 className="type-eyebrow mb-2">Explorer</h2>
                <div className="max-h-[540px] space-y-0.5 overflow-y-auto">
                  {(snap?.git_files ?? []).length > 0 && (
                    <div className="mb-3 border-b border-[var(--border-subtle)] pb-2.5">
                      <p className="mb-1 font-mono text-[10px] uppercase tracking-[0.12em] text-[var(--text-tertiary)]">
                        Modified
                      </p>
                      {snap?.git_files.map((gf) => (
                        <button
                          key={gf.path}
                          type="button"
                          onClick={() => void openFile(gf.path)}
                          className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2 py-1 text-left text-[12px] hover:bg-[var(--bg-surface)] cursor-pointer"
                        >
                          <span className="truncate font-mono text-[var(--text-primary)]">{gf.path}</span>
                          <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">{gf.status}</span>
                        </button>
                      ))}
                    </div>
                  )}
                  {renderDirEntries(snap?.top_entries ?? [], 0)}
                </div>
              </div>

              <div className="min-w-0">
                {fileLoading ? (
                  <div className="space-y-2">
                    <Skeleton className="h-5 w-48" />
                    <Skeleton className="h-64 w-full" />
                  </div>
                ) : selectedFile ? (
                  <div>
                    <div className="flex items-center justify-between border-b border-[var(--border)] pb-2.5">
                      <span className="font-mono text-[12px] text-[var(--text-primary)]">{selectedFile.path}</span>
                      <div className="flex items-center gap-2">
                        {selectedFile.redacted && <StatusBadge tone="warning">Sensitive redacted</StatusBadge>}
                        {selectedFile.truncated && <StatusBadge tone="neutral">Truncated</StatusBadge>}
                      </div>
                    </div>
                    <pre className="max-h-[520px] overflow-auto pt-4 font-mono text-[12px] leading-[1.6] text-[var(--text-body)]">
                      {selectedFile.content}
                    </pre>
                  </div>
                ) : (
                  <div className="flex min-h-[280px] items-center justify-center text-[13px] text-[var(--text-tertiary)]">
                    Select a file to inspect safely. Sensitive files (`.env`, keys, credentials) are redacted automatically.
                  </div>
                )}
              </div>
            </AnimatedContent>
          ) : tab === "git" ? (
            <AnimatedContent>
              <h2 className="type-eyebrow mb-3">
                Working tree ({snap?.git_files.length ?? 0} changed)
              </h2>
              {!snap?.is_git_repo ? (
                <p className="text-[13px] text-[var(--text-tertiary)]">Not a Git repository.</p>
              ) : snap.git_files.length === 0 ? (
                <p className="border-y border-[var(--border-subtle)] py-6 text-[13px] text-[var(--text-secondary)]">
                  Clean working tree — no uncommitted changes.
                </p>
              ) : (
                <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                  {snap.git_files.map((gf) => (
                    <li key={gf.path} className="flex items-center justify-between py-2.5 text-[12.5px]">
                      <button
                        type="button"
                        onClick={() => void openFile(gf.path)}
                        className="truncate font-mono text-[var(--text-primary)] hover:underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                      >
                        {gf.path}
                      </button>
                      <StatusBadge tone={gf.staged ? "success" : "accent"}>
                        {gf.status} {gf.staged ? "staged" : "modified"}
                      </StatusBadge>
                    </li>
                  ))}
                </ul>
              )}
            </AnimatedContent>
          ) : tab === "tests" ? (
            <AnimatedContent className="space-y-5">
              <div className="flex flex-wrap gap-2">
                <Input
                  value={testCmd}
                  onChange={(e) => setTestCmd(e.target.value)}
                  placeholder="Optional custom command (auto-detects Cargo / npm)"
                  className="flex-1 min-w-[240px]"
                  aria-label="Test command"
                />
                <Button variant="primary" disabled={testing} onClick={() => void runTests()}>
                  <Play className="h-3 w-3" aria-hidden="true" />
                  {testing ? "Running…" : "Run checks"}
                </Button>
              </div>

              {(testing || testResult) && (
                <div className="flex items-center">
                  <LatticeLoader
                    status={testing ? "working" : testResult?.passed ? "done" : "error"}
                    elapsed={testing ? undefined : testResult ? testResult.duration_ms / 1000 : undefined}
                    label="Running checks"
                    doneLabel="Passed in"
                    errorLabel="Failed after"
                    pattern="sweep"
                    grid={4}
                    shape="square"
                    cellSize={3.5}
                    gap={1.5}
                    fontSize={12.5}
                    color="var(--text-body)"
                    dotColor="var(--accent)"
                    showTimer
                  />
                </div>
              )}

              {testResult ? (
                <div className="border-t border-[var(--border)] pt-4">
                  <div className="flex items-center justify-between pb-3">
                    <span className="flex items-center gap-2 text-[12.5px] text-[var(--text-primary)]">
                      {testResult.passed ? (
                        <CheckCircle2 className="h-3.5 w-3.5 text-[var(--success)]" aria-hidden="true" />
                      ) : (
                        <XCircle className="h-3.5 w-3.5 text-[var(--error)]" aria-hidden="true" />
                      )}
                      <span className="font-mono">{testResult.command}</span>
                    </span>
                    <span className="font-mono text-[11px] text-[var(--text-tertiary)]">
                      exit {testResult.exit_code} · {testResult.duration_ms} ms
                    </span>
                  </div>
                  <pre className="max-h-[420px] overflow-auto rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 font-mono text-[11.5px] leading-[1.55] text-[var(--text-body)]">
                    {[testResult.stdout, testResult.stderr].filter(Boolean).join("\n") || "(no output)"}
                  </pre>
                </div>
              ) : (
                <EmptyState
                  icon={<Play className="h-4 w-4" aria-hidden="true" />}
                  title="No check recorded yet"
                  description="Run checks to inspect compiler, linter, and test output directly here."
                />
              )}
            </AnimatedContent>
          ) : tab === "conversations" ? (
            <AnimatedContent>
              <div className="mb-4 flex items-center justify-between gap-2">
                <h2 className="type-eyebrow">Project conversation history</h2>
                <div className="flex items-center gap-3 text-[12px]">
                  <button
                    type="button"
                    onClick={() => setRoute("memory")}
                    className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    Memory
                  </button>
                  <button
                    type="button"
                    onClick={() => setRoute("product")}
                    className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    Product plan
                  </button>
                </div>
              </div>
              {(() => {
                const projectExecs = executions.filter((e) => e.project_id === project?.id);
                if (projectExecs.length === 0) {
                  return (
                    <EmptyState
                      icon={<Terminal className="h-4 w-4" aria-hidden="true" />}
                      title="No prompts run in this project yet"
                      description="Submit a prompt from Home with this workspace selected to track project conversations here."
                    />
                  );
                }
                return (
                  <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                    {projectExecs.map((ex) => (
                      <li key={ex.id} className="py-3 space-y-1">
                        <div className="flex items-center justify-between gap-3">
                          <span className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                            {ex.prompt}
                          </span>
                          <StatusBadge tone={ex.status === "COMPLETED" ? "success" : ex.status === "FAILED" ? "error" : "neutral"}>
                            {ex.status}
                          </StatusBadge>
                        </div>
                        <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          {ex.stage_label} · {ex.model_id ?? "default model"} · {new Date(ex.created_at).toLocaleString()}
                        </p>
                      </li>
                    ))}
                  </ul>
                );
              })()}
            </AnimatedContent>
          ) : (
            <AnimatedContent>
              <h2 className="type-eyebrow mb-4">README preview</h2>
              {snap?.readme_preview ? (
                <pre className="max-w-[72ch] whitespace-pre-wrap font-sans text-[14px] leading-[1.65] text-[var(--text-body)]">
                  {snap.readme_preview}
                </pre>
              ) : (
                <p className="text-[13px] text-[var(--text-tertiary)]">
                  No README found in this project root.
                </p>
              )}
            </AnimatedContent>
          )}
        </div>
      </div>

      {/* Collapsible On-Demand Terminal Drawer */}
      <div className="shrink-0 border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)]">
        <button
          type="button"
          onClick={() => setTerminalOpen((v) => !v)}
          className="flex w-full items-center justify-between px-6 py-2 text-[11.5px] font-mono text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer md:px-10"
          aria-expanded={terminalOpen}
        >
          <span className="flex items-center gap-2">
            <Terminal className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Terminal (optional)</span>
          </span>
          {terminalOpen ? (
            <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
          ) : (
            <ChevronUp className="h-3.5 w-3.5" aria-hidden="true" />
          )}
        </button>

        {terminalOpen && (
          <div className="border-t border-[var(--border-subtle)] px-6 py-3 md:px-10">
            <form onSubmit={runCommand} className="mx-auto flex max-w-[1140px] gap-2">
              <Input
                value={termInput}
                onChange={(e) => setTermInput(e.target.value)}
                placeholder="Run a quick command in this directory (e.g. git status, cargo check)…"
                className="font-mono text-[12px]"
                aria-label="Workspace command"
              />
              <Button type="submit" size="sm" variant="primary" disabled={termBusy || !termInput.trim()}>
                {termBusy ? "Running…" : "Run"}
              </Button>
            </form>
            {termHistory.length > 0 && (
              <pre className="mx-auto mt-2.5 max-h-40 max-w-[1140px] overflow-auto rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-app)] p-2.5 font-mono text-[11px] text-[var(--text-body)]">
                {`$ ${termHistory[0].command} (exit ${termHistory[0].exit_code})\n${[termHistory[0].stdout, termHistory[0].stderr].filter(Boolean).join("\n")}`}
              </pre>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
