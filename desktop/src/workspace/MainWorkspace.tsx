import { useEffect, useMemo, useRef, useState } from "react";
import { motion, useReducedMotion } from "framer-motion";
import {
  AlertTriangle,
  ArrowUpRight,
  Bot,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  GitFork,
  Loader2,
  Minimize2,
  RotateCcw,
  ShieldAlert,
  Terminal,
  Undo2,
  User,
  Wrench,
} from "lucide-react";
import { CodeBlock } from "../components/chat/CodeBlock";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";
import { usePermissions } from "../lib/permissions-store";
import type { DaemonToolCard } from "../lib/types";
import { cn } from "../lib/utils";
import { ExecutionArcade } from "./arcade/ExecutionArcade";
import { CompactSwarmInspector } from "./CompactSwarmInspector";
import { PromptComposer } from "./PromptComposer";

function renderMarkdownBlocks(content: string) {
  const parts = content.split(/(```[\s\S]*?```)/g);
  return parts.map((part, i) => {
    if (part.startsWith("```") && part.endsWith("```")) {
      const inner = part.slice(3, -3);
      const newlineIdx = inner.indexOf("\n");
      const lang = newlineIdx >= 0 ? inner.slice(0, newlineIdx).trim() : "";
      const code = newlineIdx >= 0 ? inner.slice(newlineIdx + 1) : inner;
      return <CodeBlock key={i} code={code} language={lang || "text"} />;
    }
    return (
      <div key={i} className="whitespace-pre-wrap break-words text-[14px] leading-[1.65]">
        {part}
      </div>
    );
  });
}

function ToolCallInline({ tool }: { tool: DaemonToolCard }) {
  const [open, setOpen] = useState(tool.status === "error");
  return (
    <div className="my-2 border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer"
      >
        <div className="flex min-w-0 items-center gap-2">
          {tool.status === "running" || tool.status === "starting" ? (
            <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent)]" />
          ) : tool.status === "error" ? (
            <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[var(--error)]" />
          ) : (
            <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[var(--success)]" />
          )}
          <Wrench className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" />
          <span className="truncate font-mono text-[11.5px] font-semibold text-[var(--text-primary)]">
            {tool.name}
          </span>
        </div>
        {open ? (
          <ChevronDown className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
        ) : (
          <ChevronRight className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
        )}
      </button>
      {open && (
        <div className="space-y-2 border-t border-[var(--border-subtle)] px-3 py-2.5 font-mono text-[11px]">
          {tool.input && (
            <div>
              <div className="mb-1 type-eyebrow">Input</div>
              <pre className="max-h-40 overflow-auto border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 text-[var(--text-primary)]">
                {tool.input}
              </pre>
            </div>
          )}
          {(tool.output || tool.error) && (
            <div>
              <div className="mb-1 type-eyebrow">{tool.error ? "Error" : "Output"}</div>
              <pre
                className={cn(
                  "max-h-48 overflow-auto border border-[var(--border-subtle)] p-2",
                  tool.error
                    ? "bg-[var(--bg-surface)] text-[var(--error)]"
                    : "bg-[var(--bg-surface)] text-[var(--text-primary)]"
                )}
              >
                {tool.error || tool.output}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

interface QuickActionDef {
  id: string;
  index: string;
  title: string;
  subtitle: string;
  prompt: string;
  openTab?: "diffs" | "permissions" | "tools";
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
    openTab: "tools",
  },
];

export function MainWorkspace() {
  const {
    projects,
    activeProjectId,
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
  const daemon = useDaemonStore();
  const perms = usePermissions();
  const { openRightTab } = useLayout();
  const reduced = useReducedMotion();

  const [stdinReply, setStdinReply] = useState("");
  const endRef = useRef<HTMLDivElement | null>(null);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const usingDaemon = Boolean(daemon.activeDaemonSessionId);

  const isRunning = usingDaemon
    ? Boolean(daemon.snapshot?.is_processing)
    : Boolean(
        activeExecution &&
          !["COMPLETED", "FAILED", "CANCELLED", "TIMED_OUT", "BUDGET_EXCEEDED"].includes(
            activeExecution.status
          )
      );

  const displayMessages = useMemo(() => {
    if (usingDaemon) return daemon.messages;
    return activeMessages.map((m) => ({
      id: m.id,
      role: (m.role === "user" || m.role === "system" ? m.role : "assistant") as
        | "user"
        | "assistant"
        | "system",
      content: m.content,
      timestamp: m.created_at,
      tools: undefined as DaemonToolCard[] | undefined,
    }));
  }, [usingDaemon, daemon.messages, activeMessages]);

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [displayMessages.length, activeExecution?.output_text, isRunning]);

  const handleStartPrompt = async (trimmed: string, attachments?: string[]) => {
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

    // When Alpha Swarm (Orchestrator) is selected in the Chat model selector,
    // coordinate connected CLI agents under the inherited permission policy.
    if (perms.alphaSwarmSelected) {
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
          description: `Coordinating connected agents under '${perms.effectivePolicy.preset.replace(/_/g, " ")}' policy.`,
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
      if (daemon.snapshot?.is_processing) {
        await daemon.softInterrupt(trimmed);
      } else {
        await daemon.sendDaemonMessage({
          content: trimmed,
          workingDir: activeProject?.path ?? null,
        });
      }
      return;
    }

    // Always try attaching to the shared `alpha serve` TUI engine first so
    // ChatGPT CLI (`openai` OAuth) and Antigravity CLI (`agy` ACP) run
    // identically in the normal Desktop GUI.
    const attachedId = await daemon.attachSession({
      workingDir: activeProject?.path ?? null,
      autoStart: true,
    });
    if (attachedId) {
      await daemon.sendDaemonMessage({
        content: trimmed,
        workingDir: activeProject?.path ?? null,
      });
      return;
    }

    try {
      let convId = activeConversationId;
      if (!convId) {
        const created = await createNewChat({ projectId: activeProjectId });
        if (!created) return;
        convId = created.id;
      }
      const rec = await alphaIpc.startExecution({
        session_id: convId,
        prompt: trimmed,
        project_id: activeProjectId,
        provider_id: settings?.default_provider || null,
        model: settings?.default_model || null,
        mode: "chat",
        attachments,
      });
      upsertExecution(rec);
      await loadConversationMessages(convId);
    } catch (err) {
      pushToast({ tone: "error", title: "Execution failed", description: String(err) });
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

  return (
    <main className="relative z-10 flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {/* Live approval / stdin prompt banner */}
      {daemon.pendingStdin && (
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--warning)] bg-[var(--bg-surface)] px-5 py-2.5">
          <div className="flex min-w-0 items-center gap-2 text-[12.5px] text-[var(--text-primary)]">
            <ShieldAlert className="h-4 w-4 shrink-0 text-[var(--warning)]" />
            <span className="truncate font-medium">
              {daemon.pendingStdin.prompt || "Alpha Engine requests confirmation"}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <input
              value={stdinReply}
              onChange={(e) => setStdinReply(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  void daemon.submitStdin(stdinReply || "y");
                  setStdinReply("");
                }
              }}
              placeholder="Reply (y/n)…"
              className="swiss-input h-7 w-40 px-2 text-[12px]"
            />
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
            <button
              type="button"
              onClick={() => openRightTab("permissions")}
              className="btn-secondary btn-sm"
            >
              Inspect
            </button>
          </div>
        </div>
      )}

      {/* Central Editorial Stage or Conversation Thread */}
      <div className="flex-1 overflow-y-auto overflow-x-hidden px-6 py-6 md:px-12">
        {perms.swarmRuns.length > 0 && (
          <div className="mx-auto mb-4 max-w-[820px] space-y-2.5">
            {perms.swarmRuns.slice(0, 2).map((run) => (
              <CompactSwarmInspector
                key={run.run_id}
                run={run}
                onCancel={(id) => void perms.cancelSwarmRun(id)}
                onOpenAccess={() => openRightTab("permissions")}
              />
            ))}
          </div>
        )}
        {displayMessages.length === 0 && !isRunning && perms.swarmRuns.length === 0 ? (
          <motion.div
            initial={reduced ? false : { opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.22, ease: [0.2, 0.8, 0.2, 1] }}
            className="relative mx-auto flex min-h-full max-w-[960px] flex-col justify-center py-6"
          >
            {/* Subtle oversized architectural ALPHA watermark */}
            <div
              aria-hidden="true"
              className="alpha-watermark pointer-events-none select-none mb-2"
            >
              ALPHA
            </div>

            {/* Asymmetric TEAM TDA-inspired editorial composition */}
            <div className="grid grid-cols-1 items-end gap-6 pb-10 md:grid-cols-12">
              <div className="md:col-span-8">
                <h1 className="type-editorial-display">
                  What are we
                  <br />
                  <span className="text-[var(--accent)]">building?</span>
                </h1>
              </div>
              <div className="md:col-span-4 md:pb-2">
                <p className="max-w-[28ch] text-[14px] leading-[1.55] text-[var(--text-secondary)]">
                  One workspace. Every Alpha capability.
                </p>
              </div>
            </div>

            {/* Maximum three contextual suggestions on clean architectural grid */}
            <div className="grid grid-cols-1 border-t border-[var(--border-subtle)] sm:grid-cols-3">
              {SUGGESTIONS.map((action, idx) => (
                <button
                  key={action.id}
                  type="button"
                  onClick={() => void handleQuickAction(action)}
                  className={cn(
                    "group flex flex-col justify-between gap-4 py-5 pr-5 text-left transition-colors hover:bg-[var(--bg-surface)]/80 cursor-pointer",
                    idx > 0 && "border-t border-[var(--border-subtle)] sm:border-t-0 sm:border-l sm:pl-5"
                  )}
                >
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[11px] font-semibold text-[var(--text-secondary)]">
                      {action.index}
                    </span>
                    <ArrowUpRight className="h-4 w-4 text-[var(--text-secondary)] transition-transform duration-150 group-hover:-translate-y-0.5 group-hover:translate-x-0.5 group-hover:text-[var(--accent)]" />
                  </div>
                  <div>
                    <div className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--text-primary)] group-hover:text-[var(--accent)]">
                      {action.title}
                    </div>
                    <div className="mt-1 text-[12.5px] leading-snug text-[var(--text-secondary)]">
                      {action.subtitle}
                    </div>
                  </div>
                </button>
              ))}
            </div>
          </motion.div>
        ) : (
          <div className="mx-auto max-w-[820px] space-y-5 py-2">
            {usingDaemon && (
              <div className="flex flex-wrap items-center justify-end gap-1.5 border-b border-[var(--border-subtle)] pb-2.5">
                <button
                  type="button"
                  onClick={() => void daemon.forkActive()}
                  className="btn-secondary btn-sm"
                >
                  <GitFork className="h-3 w-3" /> Fork
                </button>
                <button
                  type="button"
                  onClick={() => void daemon.compactActive()}
                  className="btn-secondary btn-sm"
                >
                  <Minimize2 className="h-3 w-3" /> Compact
                </button>
                {daemon.canUndoRewind && (
                  <button
                    type="button"
                    onClick={() => void daemon.undoRewind()}
                    className="btn-secondary btn-sm"
                  >
                    <Undo2 className="h-3 w-3" /> Undo Rewind
                  </button>
                )}
              </div>
            )}

            {displayMessages.map((msg, idx) => {
              const isUser = msg.role === "user";
              const isSystem = msg.role === "system";
              return (
                <article
                  key={msg.id}
                  className={cn(
                    "group border p-4",
                    isUser
                      ? "border-[var(--border-strong)] bg-[var(--bg-surface)]"
                      : isSystem
                        ? "border-dashed border-[var(--border-subtle)] bg-transparent font-mono text-[12px]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)]"
                  )}
                >
                  <div className="mb-2.5 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                    <div className="flex items-center gap-2">
                      {isUser ? (
                        <User className="h-3.5 w-3.5 text-[var(--text-primary)]" />
                      ) : isSystem ? (
                        <Terminal className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                      ) : (
                        <Bot className="h-3.5 w-3.5 text-[var(--accent)]" />
                      )}
                      <span className="type-eyebrow text-[var(--text-primary)]">
                        {isUser ? "You" : isSystem ? "System" : "Alpha"}
                      </span>
                    </div>
                    {usingDaemon && isUser && (
                      <button
                        type="button"
                        onClick={() => void daemon.rewindTo(idx)}
                        title="Rewind session to this prompt"
                        className="btn-tertiary btn-sm opacity-0 transition-opacity group-hover:opacity-100"
                      >
                        <RotateCcw className="h-3 w-3" /> Rewind
                      </button>
                    )}
                  </div>

                  {msg.content && (
                    <div className="space-y-2 text-[var(--text-primary)]">
                      {renderMarkdownBlocks(msg.content)}
                    </div>
                  )}

                  {msg.tools && msg.tools.length > 0 && (
                    <div className="mt-3">
                      {msg.tools.map((t) => (
                        <ToolCallInline key={t.id} tool={t} />
                      ))}
                    </div>
                  )}
                </article>
              );
            })}

            {!usingDaemon && activeExecution && activeExecution.output_text && isRunning && (
              <article className="border border-[var(--accent)] bg-[var(--bg-surface)] p-4">
                <div className="mb-2 flex items-center gap-2 border-b border-[var(--border-subtle)] pb-2">
                  <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
                  <span className="type-eyebrow text-[var(--accent)]">Streaming</span>
                </div>
                <div className="text-[var(--text-primary)]">
                  {renderMarkdownBlocks(activeExecution.output_text)}
                </div>
              </article>
            )}

            {isRunning && (
              <div className="flex items-center gap-2 font-mono text-[11.5px] text-[var(--accent)]">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                <span>Executing turn…</span>
              </div>
            )}

            {daemon.lastError && (
              <div className="flex items-start gap-2 border border-[var(--error)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[12px] text-[var(--error)]">
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span>{daemon.lastError}</span>
              </div>
            )}

            <div ref={endRef} />
          </div>
        )}
      </div>

      {/* Bottom Dock: Contextual Mini-Game Arcade (during generation) + Rectangular Prompt Composer */}
      <div className="shrink-0 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-6 py-3.5 md:px-12">
        <div className="mx-auto max-w-[960px]">
          <ExecutionArcade isRunning={isRunning} />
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
