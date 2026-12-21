import { useMemo, useRef, useState } from "react";
import {
  CheckCircle2,
  ExternalLink,
  FlaskConical,
  Loader2,
  Play,
  Plus,
  Terminal as TerminalIcon,
  Trash2,
  X,
  XCircle,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { useDaemonStore } from "../../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { cn } from "../../lib/utils";

interface TerminalEntry {
  id: string;
  command: string;
  exitCode: number | null;
  durationMs: number;
  stdout: string;
  stderr: string;
  timestamp: string;
  via: "daemon" | "workspace";
}

interface TerminalTab {
  id: string;
  title: string;
  entries: TerminalEntry[];
  history: string[];
}

export function TerminalWorkspace() {
  const { projects, activeProjectId, pushToast } = useAppStore();
  const daemon = useDaemonStore();

  const [tabs, setTabs] = useState<TerminalTab[]>([
    { id: "term-1", title: "Terminal 1", entries: [], history: [] },
  ]);
  const [activeTabId, setActiveTabId] = useState("term-1");
  const [command, setCommand] = useState("");
  const [running, setRunning] = useState(false);
  const [historyCursor, setHistoryCursor] = useState(-1);
  const endRef = useRef<HTMLDivElement | null>(null);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const activeTab = tabs.find((t) => t.id === activeTabId) ?? tabs[0];

  const appendEntry = (tabId: string, entry: TerminalEntry) => {
    setTabs((prev) =>
      prev.map((t) =>
        t.id === tabId
          ? {
              ...t,
              entries: [...t.entries, entry],
              history: [entry.command, ...t.history.filter((c) => c !== entry.command)].slice(0, 50),
            }
          : t
      )
    );
    window.setTimeout(() => endRef.current?.scrollIntoView({ behavior: "smooth" }), 30);
  };

  const execute = async (cmdRaw: string, isTest = false) => {
    const trimmed = cmdRaw.trim();
    if (!trimmed || running) return;
    if (!isTauriRuntime()) {
      pushToast({
        tone: "info",
        title: "Desktop backend required",
        description: "Launch inside the Tauri desktop shell to execute terminal commands.",
      });
      return;
    }

    setRunning(true);
    setCommand("");
    setHistoryCursor(-1);
    const t0 = performance.now();
    const targetTab = activeTab.id;

    try {
      if (isTest && activeProjectId) {
        const res = await alphaIpc.runProjectTests(activeProjectId, trimmed === "__auto__" ? undefined : trimmed);
        appendEntry(targetTab, {
          id: `t-${Date.now()}`,
          command: trimmed === "__auto__" ? "run project tests" : trimmed,
          exitCode: res.exit_code,
          durationMs: res.duration_ms,
          stdout: res.stdout,
          stderr: res.stderr,
          timestamp: new Date().toLocaleTimeString(),
          via: "workspace",
        });
      } else if (activeProjectId) {
        const res = await alphaIpc.runWorkspaceCommand(activeProjectId, trimmed);
        appendEntry(targetTab, {
          id: `t-${Date.now()}`,
          command: trimmed,
          exitCode: res.exit_code,
          durationMs: res.duration_ms,
          stdout: res.stdout,
          stderr: res.stderr,
          timestamp: new Date().toLocaleTimeString(),
          via: "workspace",
        });
      } else if (daemon.activeDaemonSessionId) {
        const reply = await alphaIpc.daemonInputShell(daemon.activeDaemonSessionId, trimmed);
        const rec = (reply && typeof reply === "object" ? reply : {}) as Record<string, unknown>;
        appendEntry(targetTab, {
          id: `t-${Date.now()}`,
          command: `!${trimmed}`,
          exitCode: typeof rec.exit_code === "number" ? rec.exit_code : 0,
          durationMs: Math.round(performance.now() - t0),
          stdout: String(rec.output ?? rec.stdout ?? JSON.stringify(reply, null, 2)),
          stderr: String(rec.stderr ?? ""),
          timestamp: new Date().toLocaleTimeString(),
          via: "daemon",
        });
      } else {
        pushToast({
          tone: "info",
          title: "Select a workspace or attach TUI engine first",
          description: "Choose a workspace folder in the sidebar to run scoped commands.",
        });
      }
    } catch (err) {
      appendEntry(targetTab, {
        id: `t-${Date.now()}`,
        command: trimmed,
        exitCode: 1,
        durationMs: Math.round(performance.now() - t0),
        stdout: "",
        stderr: String(err),
        timestamp: new Date().toLocaleTimeString(),
        via: activeProjectId ? "workspace" : "daemon",
      });
    } finally {
      setRunning(false);
    }
  };

  const addTab = () => {
    const id = `term-${Date.now().toString(36)}`;
    setTabs((prev) => [...prev, { id, title: `Terminal ${prev.length + 1}`, entries: [], history: [] }]);
    setActiveTabId(id);
  };

  const closeTab = (id: string) => {
    if (tabs.length <= 1) return;
    const next = tabs.filter((t) => t.id !== id);
    setTabs(next);
    if (activeTabId === id) setActiveTabId(next[0].id);
  };

  return (
    <div className="flex h-full flex-1 flex-col overflow-hidden px-4 py-3 gap-3">
      {/* Terminal Tab & Controls Header */}
      <div className="swiss-panel flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-md)] px-3 py-2">
        <div className="flex flex-wrap items-center gap-1">
          {tabs.map((t) => (
            <div
              key={t.id}
              className={cn(
                "inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3 py-1 text-[12px] font-medium",
                t.id === activeTab.id
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
              )}
            >
              <button
                type="button"
                onClick={() => setActiveTabId(t.id)}
                className="inline-flex items-center gap-1.5 cursor-pointer"
              >
                <TerminalIcon className="h-3.5 w-3.5" />
                <span>{t.title}</span>
              </button>
              {tabs.length > 1 && (
                <button
                  type="button"
                  aria-label={`Close ${t.title}`}
                  onClick={() => closeTab(t.id)}
                  className="hover:text-[var(--error)] cursor-pointer"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>
          ))}
          <button
            type="button"
            onClick={addTab}
            title="New terminal tab"
            aria-label="New terminal tab"
            className="rounded-[var(--radius-sm)] p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {activeProject && (
            <span className="hidden max-w-[200px] truncate font-mono text-[10.5px] text-[var(--text-secondary)] md:inline">
              {activeProject.path}
            </span>
          )}
          {activeProjectId && (
            <>
              <button
                type="button"
                disabled={running}
                onClick={() => void execute("__auto__", true)}
                className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1 text-[11.5px] font-medium text-[var(--text-primary)] cursor-pointer"
              >
                <FlaskConical className="h-3.5 w-3.5 text-[var(--accent)]" /> Run Tests
              </button>
              <button
                type="button"
                onClick={() => void alphaIpc.launchTerminalInProject(activeProjectId)}
                className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1 text-[11.5px] font-medium text-[var(--text-primary)] cursor-pointer"
              >
                <ExternalLink className="h-3 w-3" /> External
              </button>
            </>
          )}
          <button
            type="button"
            onClick={() =>
              setTabs((prev) =>
                prev.map((t) => (t.id === activeTab.id ? { ...t, entries: [] } : t))
              )
            }
            title="Clear terminal output"
            aria-label="Clear terminal output"
            className="rounded-[var(--radius-sm)] p-1.5 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Output Stream */}
      <div className="flex-1 overflow-y-auto rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[#0C1322] p-4 font-mono text-[12px] text-[#E6EEFF] shadow-inner">
        {activeTab.entries.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-center text-[#90A4C8]">
            <TerminalIcon className="mb-2.5 h-7 w-7 opacity-70" />
            <div className="text-[13px] font-semibold text-white">Integrated Workspace Terminal</div>
            <div className="mt-1 max-w-[44ch] text-[11.5px]">
              Commands run inside your selected workspace boundary (or via the attached Alpha TUI
              engine <code>!cmd</code>) with baseline destructive-command protection.
            </div>
          </div>
        ) : (
          <div className="space-y-4">
            {activeTab.entries.map((entry) => (
              <div key={entry.id} className="space-y-1.5 border-b border-white/10 pb-3">
                <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
                  <div className="flex items-center gap-2">
                    <span className="text-[#60A5FA]">$</span>
                    <span className="font-semibold text-white">{entry.command}</span>
                  </div>
                  <div className="flex items-center gap-2 text-[10px] text-[#90A4C8]">
                    <span>{entry.durationMs}ms</span>
                    <span>{entry.timestamp}</span>
                    {entry.exitCode === 0 ? (
                      <span className="inline-flex items-center gap-1 text-[#4ADE80]">
                        <CheckCircle2 className="h-3 w-3" /> exit 0
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1 text-[#F87171]">
                        <XCircle className="h-3 w-3" /> exit {entry.exitCode ?? "?"}
                      </span>
                    )}
                  </div>
                </div>
                {entry.stdout && (
                  <pre className="max-h-72 overflow-auto whitespace-pre-wrap break-words text-[#E6EEFF]/95">
                    {entry.stdout}
                  </pre>
                )}
                {entry.stderr && (
                  <pre className="max-h-60 overflow-auto whitespace-pre-wrap break-words text-[#FCA5A5]">
                    {entry.stderr}
                  </pre>
                )}
              </div>
            ))}
            <div ref={endRef} />
          </div>
        )}
      </div>

      {/* Command Input Bar */}
      <div className="swiss-panel flex items-center gap-2 rounded-[var(--radius-sm)] px-3.5 py-2">
        <span className="font-mono text-[13px] font-bold text-[var(--accent)]">$</span>
        <input
          value={command}
          onChange={(e) => setCommand(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              void execute(command);
            } else if (e.key === "ArrowUp" && activeTab.history.length > 0) {
              e.preventDefault();
              const nextIdx = Math.min(activeTab.history.length - 1, historyCursor + 1);
              setHistoryCursor(nextIdx);
              setCommand(activeTab.history[nextIdx]);
            } else if (e.key === "ArrowDown") {
              e.preventDefault();
              const nextIdx = historyCursor - 1;
              if (nextIdx < 0) {
                setHistoryCursor(-1);
                setCommand("");
              } else {
                setHistoryCursor(nextIdx);
                setCommand(activeTab.history[nextIdx]);
              }
            }
          }}
          placeholder="Run a shell command (e.g. git status, npm test, cargo check)…"
          className="flex-1 bg-transparent font-mono text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)]/80 focus:outline-none"
        />
        <button
          type="button"
          disabled={running || !command.trim()}
          onClick={() => void execute(command)}
          className="btn-primary inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] px-4 text-[12px] font-semibold cursor-pointer disabled:cursor-not-allowed"
        >
          {running ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Play className="h-3 w-3 fill-current" />}
          Run
        </button>
      </div>
    </div>
  );
}
