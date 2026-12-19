import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { ArrowUp, Paperclip, SlidersHorizontal, Square, X } from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { ExecutionMode } from "../../lib/types";
import { cn, formatBytes } from "../../lib/utils";
import { Input, Kbd, Select } from "../ui";

export interface ComposerAttachment {
  name: string;
  size: number;
}

const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;
const BLOCKED_EXT = /\.(exe|dll|so|dylib|msi|dmg|iso)$/i;

const MODE_DESCRIPTIONS: Record<ExecutionMode, string> = {
  assist: "Drafts changes and checks with you before making impactful edits.",
  review: "Produces an execution plan first and waits for confirmation.",
  autonomous: "Dispatches tasks directly using the local `alpha run` runtime.",
};

interface PromptComposerProps {
  prompt: string;
  onPromptChange: (value: string) => void;
  selectedProjectId: string;
  onProjectChange: (id: string) => void;
  selectedModel: string;
  onModelChange: (model: string) => void;
  mode: ExecutionMode;
  onModeChange: (mode: ExecutionMode) => void;
  attachments: ComposerAttachment[];
  onAttachmentsChange: React.Dispatch<React.SetStateAction<ComposerAttachment[]>>;
  submitting: boolean;
  activeTaskId: string | null;
  onSubmit: () => void;
  onStop: () => void;
  textareaRef: React.RefObject<HTMLTextAreaElement | null>;
}

export function PromptComposer({
  prompt,
  onPromptChange,
  selectedProjectId,
  onProjectChange,
  selectedModel,
  onModelChange,
  mode,
  onModeChange,
  attachments,
  onAttachmentsChange,
  submitting,
  activeTaskId,
  onSubmit,
  onStop,
  textareaRef,
}: PromptComposerProps) {
  const {
    projects,
    overview,
    settings,
    refreshSettings,
    requestProjectsModal,
    pushToast,
  } = useAppStore();
  const reduced = useReducedMotion();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const configButtonRef = useRef<HTMLButtonElement | null>(null);
  const [focused, setFocused] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [attachError, setAttachError] = useState<string | null>(null);
  const [configOpen, setConfigOpen] = useState(false);
  const [modeHelpOpen, setModeHelpOpen] = useState(false);
  const [maxAgents, setMaxAgents] = useState(settings?.swarm_max_concurrent_agents ?? 8);
  const [maxDepth, setMaxDepth] = useState(settings?.swarm_max_delegation_depth ?? 2);
  const [tokenBudget, setTokenBudget] = useState(settings?.swarm_default_token_budget ?? 200000);

  useEffect(() => {
    setMaxAgents(settings?.swarm_max_concurrent_agents ?? 8);
    setMaxDepth(settings?.swarm_max_delegation_depth ?? 2);
    setTokenBudget(settings?.swarm_default_token_budget ?? 200000);
  }, [
    settings?.swarm_max_concurrent_agents,
    settings?.swarm_max_delegation_depth,
    settings?.swarm_default_token_budget,
  ]);

  useEffect(() => {
    if (!configOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setConfigOpen(false);
        configButtonRef.current?.focus({ preventScroll: true });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [configOpen]);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(220, Math.max(52, el.scrollHeight))}px`;
  }, [prompt, textareaRef]);

  const activeProjects = projects.filter((p) => !p.archived);
  const providerOptions = settings?.providers ?? [];
  const runtimeReady = isTauriRuntime() && Boolean(overview?.alpha_binary_path);
  const canSubmit = Boolean(prompt.trim()) && runtimeReady && !submitting;

  const disabledReason = !isTauriRuntime()
    ? "Desktop backend offline — launch via Tauri to run tasks."
    : !overview?.alpha_binary_path
      ? "`alpha` binary not detected on PATH — build it from source to dispatch tasks."
      : null;

  const addFiles = (files: FileList | File[]) => {
    setAttachError(null);
    const list = Array.from(files);
    const next: ComposerAttachment[] = [];
    for (const f of list) {
      if (BLOCKED_EXT.test(f.name)) {
        setAttachError(`Unsupported binary file type: ${f.name}`);
        continue;
      }
      if (f.size > MAX_ATTACHMENT_BYTES) {
        setAttachError(`${f.name} exceeds 25 MB limit.`);
        continue;
      }
      next.push({ name: f.name, size: f.size });
    }
    if (next.length > 0) {
      onAttachmentsChange((prev) => {
        const seen = new Set(prev.map((p) => p.name));
        return [...prev, ...next.filter((n) => !seen.has(n.name))];
      });
    }
  };

  const handleDrop = (e: React.DragEvent<HTMLFormElement>) => {
    e.preventDefault();
    setDragging(false);
    if (e.dataTransfer.files?.length) addFiles(e.dataTransfer.files);
  };

  const saveAgentConfig = async () => {
    try {
      await alphaIpc.saveSettings({
        swarm_max_concurrent_agents: Math.max(1, Math.min(64, maxAgents)),
        swarm_max_delegation_depth: Math.max(1, Math.min(5, maxDepth)),
        swarm_default_token_budget: Math.max(10000, tokenBudget),
      });
      await refreshSettings();
      setConfigOpen(false);
      pushToast({ title: "Agent & context limits saved", tone: "success" });
    } catch (err) {
      pushToast({
        title: "Cannot save limits offline",
        description: String(err),
        tone: "warning",
      });
    }
  };

  return (
    <div className="alpha-composer-dock sticky bottom-0 z-10 w-full px-6 pt-4 pb-4 md:px-10">
      <div className="mx-auto w-full max-w-[760px] relative">
        <AnimatePresence>
          {configOpen && (
            <>
              <div className="fixed inset-0 z-20" onClick={() => setConfigOpen(false)} aria-hidden="true" />
              <motion.div
                role="dialog"
                aria-label="Context and agent configuration"
                initial={reduced ? false : { opacity: 0, y: 6, scale: 0.98 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={reduced ? undefined : { opacity: 0, y: 4, scale: 0.98 }}
                transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                className="absolute right-0 bottom-[calc(100%+10px)] z-30 w-80 rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg-composer)] p-4"
                style={{ boxShadow: "var(--shadow-lg)" }}
              >
                <div className="mb-3 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                  <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
                    Agent & context limits
                  </span>
                  <button
                    type="button"
                    onClick={() => setConfigOpen(false)}
                    aria-label="Close configuration"
                    className="rounded p-0.5 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </div>
                <div className="space-y-3">
                  <div>
                    <label className="mb-1 flex justify-between text-[11.5px] text-[var(--text-secondary)]">
                      <span>Max concurrent agents</span>
                      <span className="font-mono text-[var(--text-tertiary)]">1–64</span>
                    </label>
                    <Input
                      type="number"
                      min={1}
                      max={64}
                      value={maxAgents}
                      onChange={(e) => setMaxAgents(Number(e.target.value) || 1)}
                    />
                  </div>
                  <div>
                    <label className="mb-1 flex justify-between text-[11.5px] text-[var(--text-secondary)]">
                      <span>Delegation depth</span>
                      <span className="font-mono text-[var(--text-tertiary)]">1–5</span>
                    </label>
                    <Input
                      type="number"
                      min={1}
                      max={5}
                      value={maxDepth}
                      onChange={(e) => setMaxDepth(Number(e.target.value) || 1)}
                    />
                  </div>
                  <div>
                    <label className="mb-1 flex justify-between text-[11.5px] text-[var(--text-secondary)]">
                      <span>Token budget per agent</span>
                      <span className="font-mono text-[var(--text-tertiary)]">≥10k</span>
                    </label>
                    <Input
                      type="number"
                      min={10000}
                      step={10000}
                      value={tokenBudget}
                      onChange={(e) => setTokenBudget(Number(e.target.value) || 10000)}
                    />
                  </div>
                  <p className="text-[11px] leading-[1.45] text-[var(--text-tertiary)]">
                    Applies to local swarm configuration only. No synthetic agents are created.
                  </p>
                  <div className="flex justify-end pt-1">
                    <button
                      type="button"
                      disabled={!isTauriRuntime()}
                      onClick={() => void saveAgentConfig()}
                      className="h-7 rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 text-[12px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:bg-[var(--bg-active)] disabled:text-[var(--text-disabled)] cursor-pointer"
                    >
                      Apply
                    </button>
                  </div>
                </div>
              </motion.div>
            </>
          )}
        </AnimatePresence>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (canSubmit) onSubmit();
          }}
          onDragOver={(e) => {
            e.preventDefault();
            if (!dragging) setDragging(true);
          }}
          onDragLeave={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
              setDragging(false);
            }
          }}
          onDrop={handleDrop}
          style={{
            boxShadow: focused ? "var(--shadow-composer-focus)" : "var(--shadow-composer)",
          }}
          className={cn(
            "relative rounded-[var(--radius-xl)] bg-[var(--bg-composer)] p-3.5 transition-shadow duration-200",
            dragging && "outline-2 outline-dashed outline-[var(--accent)] outline-offset-2"
          )}
        >
          {dragging && (
            <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center rounded-[var(--radius-xl)] bg-[var(--accent-soft)]">
              <span className="font-mono text-[12px] text-[var(--text-primary)]">
                Drop files to attach (max 25 MB)
              </span>
            </div>
          )}

          {attachments.length > 0 && (
            <div className="mb-2.5 flex flex-wrap gap-1.5 px-1">
              {attachments.map((file) => (
                <span
                  key={file.name}
                  className="inline-flex items-center gap-1.5 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-body)]"
                >
                  <span className="max-w-[180px] truncate">{file.name}</span>
                  <span className="text-[10px] text-[var(--text-tertiary)]">{formatBytes(file.size)}</span>
                  <button
                    type="button"
                    aria-label={`Remove ${file.name}`}
                    onClick={() => onAttachmentsChange((prev) => prev.filter((f) => f.name !== file.name))}
                    className="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3 w-3" aria-hidden="true" />
                  </button>
                </span>
              ))}
            </div>
          )}

          {attachError && (
            <p role="alert" className="mb-2 px-1 text-[11.5px] text-[var(--text-primary)] border-l-2 border-[var(--error)] pl-2">
              {attachError}
            </p>
          )}

          <textarea
            ref={textareaRef}
            value={prompt}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            onChange={(e) => onPromptChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                if (canSubmit) onSubmit();
              } else if (e.key === "Escape") {
                setConfigOpen(false);
                setModeHelpOpen(false);
                e.currentTarget.blur();
              }
            }}
            rows={2}
            placeholder="Describe a change, paste an issue, or ask about your workspace…"
            aria-label="Command prompt"
            className="alpha-composer-input w-full resize-none bg-transparent px-1.5 pt-0.5 pb-2 text-[14.5px] leading-[1.52] tracking-[-0.01em] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] overflow-y-auto"
          />

          <div className="mt-1 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5 px-0.5">
            <div className="flex flex-wrap items-center gap-1.5">
              <input
                ref={fileInputRef}
                type="file"
                multiple
                className="hidden"
                onChange={(e) => {
                  if (e.target.files?.length) addFiles(e.target.files);
                  e.target.value = "";
                }}
              />
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                aria-label="Attach files"
                title="Attach files (or drag and drop)"
                className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              >
                <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
              </button>

              <Select
                aria-label="Select workspace"
                value={selectedProjectId}
                onChange={(e) => {
                  if (e.target.value === "__create__") {
                    requestProjectsModal("create");
                    return;
                  }
                  onProjectChange(e.target.value);
                }}
                className="h-7 max-w-[155px] border-transparent bg-[var(--bg-surface)] text-[12px] hover:border-[var(--border)]"
              >
                <option value="">No workspace</option>
                {activeProjects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
                <option value="__create__">+ Create workspace…</option>
              </Select>

              <Select
                aria-label="Select model"
                value={selectedModel}
                onChange={(e) => onModelChange(e.target.value)}
                className="h-7 max-w-[160px] border-transparent bg-[var(--bg-surface)] text-[12px] hover:border-[var(--border)]"
              >
                <option value="">Default model</option>
                {providerOptions.map((p) => {
                  const available = p.configured || p.local;
                  return (
                    <option
                      key={p.id}
                      value={p.default_model || p.id}
                      disabled={!available}
                    >
                      {p.name}{!available ? " (unavailable)" : ""}
                    </option>
                  );
                })}
              </Select>

              <div className="relative">
                <Select
                  aria-label="Execution mode"
                  title={MODE_DESCRIPTIONS[mode]}
                  value={mode}
                  onFocus={() => setModeHelpOpen(true)}
                  onBlur={() => setModeHelpOpen(false)}
                  onChange={(e) => onModeChange(e.target.value as ExecutionMode)}
                  className="h-7 border-transparent bg-[var(--bg-surface)] text-[12px] hover:border-[var(--border)]"
                >
                  <option value="assist">Assist</option>
                  <option value="review">Plan</option>
                  <option value="autonomous" disabled={!runtimeReady}>
                    Autonomous{!runtimeReady ? " (offline)" : ""}
                  </option>
                </Select>
                {modeHelpOpen && (
                  <div
                    role="tooltip"
                    className="pointer-events-none absolute left-0 bottom-[calc(100%+8px)] z-30 w-56 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-composer)] px-2.5 py-2 text-[11px] leading-[1.45] text-[var(--text-secondary)]"
                    style={{ boxShadow: "var(--shadow-md)" }}
                  >
                    {MODE_DESCRIPTIONS[mode]}
                  </div>
                )}
              </div>

              <button
                ref={configButtonRef}
                type="button"
                onClick={() => setConfigOpen((v) => !v)}
                aria-label="Agent and context limits"
                aria-expanded={configOpen}
                title={`Max ${maxAgents} agents · depth ${maxDepth} · ${Math.round(tokenBudget / 1000)}k token budget`}
                className={cn(
                  "flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 font-mono text-[11px] transition-colors cursor-pointer",
                  configOpen
                    ? "bg-[var(--bg-elevated)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                <SlidersHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
                <span className="hidden sm:inline">{maxAgents}x</span>
              </button>
            </div>

            <div className="flex items-center gap-2">
              <span className="hidden sm:inline-flex items-center gap-1 text-[11px] text-[var(--text-tertiary)]">
                <Kbd>↵</Kbd>
                <span className="opacity-60">/</span>
                <Kbd>⇧↵</Kbd>
              </span>

              {submitting || activeTaskId ? (
                <button
                  type="button"
                  onClick={onStop}
                  aria-label="Stop running task"
                  title="Stop"
                  className="inline-flex h-7 items-center gap-1.5 rounded-full border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-2.5 text-[11.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-active)] transition-colors cursor-pointer"
                >
                  <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                  <span>Stop</span>
                </button>
              ) : (
                <button
                  type="submit"
                  disabled={!canSubmit}
                  aria-label="Submit prompt"
                  title={disabledReason ?? "Submit (Enter)"}
                  className="inline-flex h-7 items-center gap-1.5 rounded-full bg-[var(--accent)] px-3 text-[12px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] transition-all active:scale-[0.97] disabled:bg-[var(--bg-active)] disabled:text-[var(--text-disabled)] disabled:border disabled:border-[var(--border)] disabled:pointer-events-none cursor-pointer"
                >
                  <span>Run</span>
                  <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              )}
            </div>
          </div>

          {disabledReason && prompt.trim().length > 0 && (
            <p className="mt-2 border-t border-[var(--border-subtle)] pt-2 font-mono text-[11px] text-[var(--text-tertiary)]">
              {disabledReason}
            </p>
          )}
        </form>
      </div>
    </div>
  );
}
