import { useCallback, useEffect, useState } from "react";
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
import { Button, EmptyState, Input, Panel, Skeleton, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { FileReadResult, TestRunResult, WorkspaceSnapshot } from "../lib/types";
import { cn, formatBytes, friendlyAgentStatus } from "../lib/utils";

type WorkspaceTab = "overview" | "files" | "git" | "tests" | "preview";

export default function WorkspacePage() {
  const { activeProjectId, projects, setRoute, agents, pushToast, refreshActivity, refreshProjects } = useAppStore();
  const project = projects.find((p) => p.id === activeProjectId) ?? null;

  const [tab, setTab] = useState<WorkspaceTab>("overview");
  const [snap, setSnap] = useState<WorkspaceSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [selectedFile, setSelectedFile] = useState<FileReadResult | null>(null);
  const [fileLoading, setFileLoading] = useState(false);

  const [testCmd, setTestCmd] = useState("");
  const [testResult, setTestResult] = useState<TestRunResult | null>(null);
  const [testing, setTesting] = useState(false);

  const [terminalOpen, setTerminalOpen] = useState(false);
  const [termInput, setTermInput] = useState("");
  const [termHistory, setTermHistory] = useState<TestRunResult[]>([]);
  const [termBusy, setTermBusy] = useState(false);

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
    void loadSnapshot();
  }, [loadSnapshot]);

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
      <div className="mx-auto max-w-4xl px-6 py-16">
        <EmptyState
          icon={<FolderGit2 className="h-5 w-5" aria-hidden="true" />}
          title="No project selected"
          description="Pick a project from your gallery or import a local folder to open the workspace."
          action={
            <Button variant="primary" onClick={() => setRoute("projects")}>
              Go to Projects
            </Button>
          }
        />
      </div>
    );
  }

  const projectAgents = agents?.agents.filter((a) => !a.assigned_task || a.label.length > 0) ?? [];

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Workspace Header */}
      <div className="shrink-0 border-b border-[var(--border)] bg-[var(--bg-app)] px-6 pt-5 pb-0">
        <div className="flex flex-wrap items-start justify-between gap-3 pb-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2.5">
              <h1 className="truncate text-[22px] font-medium text-[var(--text-primary)]">{project.name}</h1>
              {snap?.branch && (
                <span className="inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                  <GitBranch className="h-3 w-3" aria-hidden="true" />
                  {snap.branch}
                </span>
              )}
            </div>
            <p className="mt-0.5 truncate font-mono text-[12px] text-[var(--text-tertiary)]">{project.path}</p>
          </div>

          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={() => void loadSnapshot()} disabled={loading}>
              <RefreshCw className={cn("h-3.5 w-3.5", loading && "animate-spin")} aria-hidden="true" />
              Refresh
            </Button>
            <Button variant="secondary" size="sm" onClick={() => void runTests()} disabled={testing}>
              <Play className="h-3.5 w-3.5" aria-hidden="true" />
              {testing ? "Checking…" : "Run tests"}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void alphaIpc.launchTerminalInProject(project.id).catch((e) =>
                pushToast({ title: "Could not open external terminal", description: String(e), tone: "error" })
              )}
            >
              <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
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
              onCommit={() => {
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
                  );
              }}
            />
          </div>
        </div>

        {/* Simple tab bar */}
        <nav aria-label="Workspace sections" className="flex items-center gap-1 overflow-x-auto">
          {(
            [
              { id: "overview", label: "Overview" },
              { id: "files", label: "Changed & files" },
              { id: "git", label: `Git (${snap?.git_files.length ?? 0})` },
              { id: "tests", label: "Tests" },
              { id: "preview", label: "Preview" },
            ] as { id: WorkspaceTab; label: string }[]
          ).map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={cn(
                "relative px-3 pb-2.5 pt-1 text-[13px] font-medium transition-colors whitespace-nowrap cursor-pointer",
                tab === t.id ? "text-[var(--text-primary)]" : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              )}
            >
              {t.label}
              {tab === t.id && (
                <span className="absolute inset-x-2 bottom-0 h-[2px] rounded-full bg-[var(--accent)]" />
              )}
            </button>
          ))}
        </nav>
      </div>

      {/* Main Content */}
      <div className="flex-1 overflow-y-auto px-6 py-5">
        {loading && !snap ? (
          <div className="space-y-3">
            <Skeleton className="h-24 w-full" />
            <Skeleton className="h-44 w-full" />
          </div>
        ) : tab === "overview" ? (
          <AnimatedContent className="grid grid-cols-1 gap-5 lg:grid-cols-3">
            <div className="space-y-4 lg:col-span-2">
              <Panel className="p-4">
                <h2 className="text-[14px] font-medium text-[var(--text-primary)]">Project summary</h2>
                <div className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-4">
                  <div>
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">Changed files</p>
                    <p className="mt-0.5 font-mono text-[18px] font-medium text-[var(--text-primary)]">
                      {snap?.git_files.length ?? 0}
                    </p>
                  </div>
                  <div>
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">Branch</p>
                    <p className="mt-0.5 truncate font-mono text-[14px] font-medium text-[var(--text-primary)]">
                      {snap?.branch ?? "None"}
                    </p>
                  </div>
                  <div>
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">Stack</p>
                    <p className="mt-0.5 truncate text-[13px] font-medium text-[var(--text-primary)]">
                      {project.tech_stack.join(", ") || "General"}
                    </p>
                  </div>
                  <div>
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">Last test</p>
                    <p className="mt-0.5 text-[13px] font-medium text-[var(--text-primary)]">
                      {(testing || testResult) && (
              <div className="flex items-center px-1">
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

            {testResult ? (testResult.passed ? "Passed" : "Failed") : "Not run"}
                    </p>
                  </div>
                </div>
              </Panel>

              <Panel className="p-4">
                <div className="mb-3 flex items-center justify-between">
                  <h2 className="text-[14px] font-medium text-[var(--text-primary)]">Files at root</h2>
                  <button
                    type="button"
                    onClick={() => setTab("files")}
                    className="text-[12px] text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                  >
                    Browse files
                  </button>
                </div>
                <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
                  {(snap?.top_entries ?? []).slice(0, 12).map((entry) => (
                    <button
                      key={entry.path}
                      type="button"
                      disabled={entry.is_dir}
                      onClick={() => !entry.is_dir && void openFile(entry.name)}
                      className={cn(
                        "flex items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2.5 py-1.5 text-left text-[12.5px]",
                        entry.is_dir
                          ? "text-[var(--text-secondary)]"
                          : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                      )}
                    >
                      <span className="flex items-center gap-2 min-w-0">
                        {entry.is_dir ? (
                          <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                        ) : (
                          <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
                        )}
                        <span className="truncate font-mono">{entry.name}</span>
                      </span>
                      {!entry.is_dir && (
                        <span className="shrink-0 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          {formatBytes(entry.size_bytes)}
                        </span>
                      )}
                    </button>
                  ))}
                </div>
              </Panel>
            </div>

            <div className="space-y-4">
              <Panel className="p-4">
                <div className="mb-2.5 flex items-center gap-2">
                  <Bot className="h-4 w-4 text-[var(--text-tertiary)]" aria-hidden="true" />
                  <h2 className="text-[13.5px] font-medium text-[var(--text-primary)]">Agent activity</h2>
                </div>
                {projectAgents.length === 0 ? (
                  <p className="text-[12.5px] text-[var(--text-tertiary)]">
                    No agents are currently attached to this workspace.
                  </p>
                ) : (
                  <ul className="space-y-2">
                    {projectAgents.slice(0, 4).map((a) => {
                      const st = friendlyAgentStatus(a.status);
                      return (
                        <li key={a.id} className="rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2.5">
                          <div className="flex items-center justify-between gap-2">
                            <span className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">{a.label}</span>
                            <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                          </div>
                        </li>
                      );
                    })}
                  </ul>
                )}
              </Panel>

              <Panel className="p-4">
                <h2 className="mb-2.5 text-[13.5px] font-medium text-[var(--text-primary)]">Recent commits</h2>
                {(snap?.recent_commits ?? []).length === 0 ? (
                  <p className="text-[12.5px] text-[var(--text-tertiary)]">No Git commits found yet.</p>
                ) : (
                  <ul className="space-y-2">
                    {snap?.recent_commits.slice(0, 5).map((c) => (
                      <li key={c.hash} className="text-[12px]">
                        <p className="truncate font-medium text-[var(--text-primary)]">{c.summary}</p>
                        <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          {c.hash} · {c.relative_date}
                        </p>
                      </li>
                    ))}
                  </ul>
                )}
              </Panel>
            </div>
          </AnimatedContent>
        ) : tab === "files" ? (
          <AnimatedContent className="grid grid-cols-1 gap-4 lg:grid-cols-3">
            <Panel className="p-3 lg:col-span-1">
              <h2 className="mb-2 px-1 text-[12.5px] font-medium text-[var(--text-secondary)]">
                Workspace files
              </h2>
              <div className="max-h-[520px] space-y-0.5 overflow-y-auto">
                {(snap?.git_files ?? []).length > 0 && (
                  <div className="mb-2 border-b border-[var(--border-subtle)] pb-2">
                    <p className="px-2 pb-1 text-[10.5px] font-medium uppercase tracking-wider text-[var(--text-tertiary)]">
                      Changed
                    </p>
                    {snap?.git_files.map((gf) => (
                      <button
                        key={gf.path}
                        type="button"
                        onClick={() => void openFile(gf.path)}
                        className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer"
                      >
                        <span className="truncate font-mono text-[var(--text-primary)]">{gf.path}</span>
                        <span className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)]">{gf.status}</span>
                      </button>
                    ))}
                  </div>
                )}
                {(snap?.top_entries ?? []).map((entry) => (
                  <button
                    key={entry.path}
                    type="button"
                    disabled={entry.is_dir}
                    onClick={() => !entry.is_dir && void openFile(entry.name)}
                    className={cn(
                      "flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px]",
                      entry.is_dir
                        ? "text-[var(--text-tertiary)]"
                        : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    )}
                  >
                    {entry.is_dir ? (
                      <FolderOpen className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                    ) : (
                      <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
                    )}
                    <span className="truncate font-mono">{entry.name}</span>
                  </button>
                ))}
              </div>
            </Panel>

            <Panel className="overflow-hidden lg:col-span-2">
              {fileLoading ? (
                <div className="p-4 space-y-2">
                  <Skeleton className="h-5 w-48" />
                  <Skeleton className="h-64 w-full" />
                </div>
              ) : selectedFile ? (
                <div className="flex h-full flex-col">
                  <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--bg-elevated)] px-4 py-2">
                    <span className="font-mono text-[12px] text-[var(--text-primary)]">{selectedFile.path}</span>
                    <div className="flex items-center gap-2">
                      {selectedFile.redacted && <StatusBadge tone="warning">Sensitive file redacted</StatusBadge>}
                      {selectedFile.truncated && <StatusBadge tone="neutral">Truncated</StatusBadge>}
                    </div>
                  </div>
                  <pre className="max-h-[500px] overflow-auto p-4 font-mono text-[12px] leading-relaxed text-[var(--text-primary)]">
                    {selectedFile.content}
                  </pre>
                </div>
              ) : (
                <div className="flex h-full min-h-[280px] items-center justify-center p-6 text-[13px] text-[var(--text-tertiary)]">
                  Select a file to inspect it safely. Sensitive files (`.env`, private keys, credentials) are redacted automatically.
                </div>
              )}
            </Panel>
          </AnimatedContent>
        ) : tab === "git" ? (
          <AnimatedContent className="space-y-4">
            <Panel className="p-4">
              <h2 className="mb-3 text-[14px] font-medium text-[var(--text-primary)]">
                Working tree status ({snap?.git_files.length ?? 0} changed)
              </h2>
              {!snap?.is_git_repo ? (
                <p className="text-[13px] text-[var(--text-tertiary)]">This directory is not a Git repository.</p>
              ) : snap.git_files.length === 0 ? (
                <p className="text-[13px] text-[var(--text-secondary)]">Clean working tree — no uncommitted changes.</p>
              ) : (
                <ul className="divide-y divide-[var(--border-subtle)]">
                  {snap.git_files.map((gf) => (
                    <li key={gf.path} className="flex items-center justify-between py-2 text-[12.5px]">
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
            </Panel>
          </AnimatedContent>
        ) : tab === "tests" ? (
          <AnimatedContent className="space-y-4">
            <Panel className="p-4">
              <div className="flex flex-wrap gap-2">
                <Input
                  value={testCmd}
                  onChange={(e) => setTestCmd(e.target.value)}
                  placeholder="Optional custom command (auto-detects Cargo / npm)"
                  className="flex-1 min-w-[240px]"
                  aria-label="Test command"
                />
                <Button variant="primary" disabled={testing} onClick={() => void runTests()}>
                  <Play className="h-3.5 w-3.5" aria-hidden="true" />
                  {testing ? "Running…" : "Run checks"}
                </Button>
              </div>
            </Panel>

            {(testing || testResult) && (
              <div className="flex items-center px-1">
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
              <Panel className="overflow-hidden">
                <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--bg-elevated)] px-4 py-2.5">
                  <span className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
                    {testResult.passed ? (
                      <CheckCircle2 className="h-4 w-4 text-[var(--success)]" aria-hidden="true" />
                    ) : (
                      <XCircle className="h-4 w-4 text-[var(--error)]" aria-hidden="true" />
                    )}
                    <span className="font-mono text-[12px]">{testResult.command}</span>
                  </span>
                  <span className="font-mono text-[11.5px] text-[var(--text-tertiary)]">
                    exit {testResult.exit_code} · {testResult.duration_ms} ms
                  </span>
                </div>
                <pre className="max-h-[420px] overflow-auto p-4 font-mono text-[11.5px] leading-relaxed text-[var(--text-primary)]">
                  {[testResult.stdout, testResult.stderr].filter(Boolean).join("\n") || "(no output)"}
                </pre>
              </Panel>
            ) : (
              <EmptyState
                icon={<Play className="h-4 w-4" aria-hidden="true" />}
                title="No test run recorded yet"
                description="Run checks to see real compiler, linter, and test results here."
              />
            )}
          </AnimatedContent>
        ) : (
          <AnimatedContent>
            <Panel className="p-5">
              <h2 className="text-[14px] font-medium text-[var(--text-primary)]">README preview</h2>
              {snap?.readme_preview ? (
                <pre className="mt-3 max-h-[520px] overflow-auto whitespace-pre-wrap font-sans text-[13px] leading-relaxed text-[var(--text-secondary)]">
                  {snap.readme_preview}
                </pre>
              ) : (
                <p className="mt-2 text-[13px] text-[var(--text-tertiary)]">
                  No README found in this project root.
                </p>
              )}
            </Panel>
          </AnimatedContent>
        )}
      </div>

      {/* Collapsible On-Demand Terminal Drawer (secondary, never dominates) */}
      <div className="shrink-0 border-t border-[var(--border)] bg-[var(--bg-sidebar)]">
        <button
          type="button"
          onClick={() => setTerminalOpen((v) => !v)}
          className="flex w-full items-center justify-between px-6 py-2 text-[12px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
          aria-expanded={terminalOpen}
        >
          <span className="flex items-center gap-2">
            <Terminal className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Terminal access (optional)</span>
          </span>
          {terminalOpen ? (
            <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
          ) : (
            <ChevronUp className="h-3.5 w-3.5" aria-hidden="true" />
          )}
        </button>

        {terminalOpen && (
          <div className="border-t border-[var(--border-subtle)] px-6 py-3">
            <form onSubmit={runCommand} className="flex gap-2">
              <Input
                value={termInput}
                onChange={(e) => setTermInput(e.target.value)}
                placeholder="Run a quick command in this project folder (e.g. git status, cargo check)…"
                className="font-mono text-[12px]"
                aria-label="Workspace command"
              />
              <Button type="submit" size="sm" variant="primary" disabled={termBusy || !termInput.trim()}>
                {termBusy ? "Running…" : "Run"}
              </Button>
            </form>
            {termHistory.length > 0 && (
              <pre className="mt-2.5 max-h-40 overflow-auto rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-input)] p-2.5 font-mono text-[11.5px] text-[var(--text-primary)]">
                {`$ ${termHistory[0].command} (exit ${termHistory[0].exit_code})\n${[termHistory[0].stdout, termHistory[0].stderr].filter(Boolean).join("\n")}`}
              </pre>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
