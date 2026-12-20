import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Cpu, Layers, Square, X } from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  AgentRoleProfile,
  AssignmentMode,
  ExecutionRecord,
  OrchestrationConfig,
  ProviderRegistryEntry,
} from "../../lib/types";
import { isTerminalExecutionStatus } from "../../lib/types";
import { cn } from "../../lib/utils";
import { ModelSelector } from "../model-selector";
import { ContextualPopover } from "../studio/ContextualPopover";

const PRESETS: { id: "minimal" | "standard" | "full"; label: string; desc: string }[] = [
  { id: "minimal", label: "Minimal", desc: "Orchestrator + Developer" },
  { id: "standard", label: "Standard", desc: "Orchestrator + Developer + Reviewer" },
  { id: "full", label: "Full", desc: "Research + Developer + Reviewer + Tester" },
];

const ASSIGNMENT_MODES: { id: AssignmentMode; label: string; desc: string }[] = [
  { id: "single", label: "Single", desc: "All workers use orchestrator model" },
  { id: "per_agent", label: "Per agent", desc: "Each worker uses its assigned model" },
  { id: "auto", label: "Auto", desc: "Role profile assignments (explicit opt-in)" },
];

const PRESET_WORKERS: Record<string, { id: string; label: string; role: string }[]> = {
  minimal: [{ id: "developer", label: "Developer", role: "coder" }],
  standard: [
    { id: "developer", label: "Developer", role: "coder" },
    { id: "reviewer", label: "Reviewer", role: "reviewer" },
  ],
  full: [
    { id: "research", label: "Research", role: "researcher" },
    { id: "developer", label: "Developer", role: "coder" },
    { id: "reviewer", label: "Reviewer", role: "reviewer" },
    { id: "tester", label: "Tester", role: "tester" },
  ],
};

export interface OrchestrationPanelProps {
  open: boolean;
  anchorRef: React.RefObject<HTMLElement | null>;
  config: OrchestrationConfig;
  multiAgentEnabled: boolean;
  onMultiAgentChange: (enabled: boolean) => void;
  onConfigChange: (next: OrchestrationConfig) => void;
  onClose: (restoreFocus?: boolean) => void;
  onOpenSettings: () => void;
  fallbackProviderId: string | null;
  fallbackModel: string;
  activeExecutions?: ExecutionRecord[];
  onStopExecution?: (execId: string) => void;
}

/**
 * Compact orchestration control popover invoked from the Chat Composer.
 * Reuses real `desktop-orchestration.json` and `desktop-agent-profiles.json`.
 * Never fabricates worker status or hides the actual orchestrator/worker model bindings.
 */
export function OrchestrationPanel({
  open,
  anchorRef,
  config,
  multiAgentEnabled,
  onMultiAgentChange,
  onConfigChange,
  onClose,
  onOpenSettings,
  fallbackProviderId,
  fallbackModel,
  activeExecutions = [],
  onStopExecution,
}: OrchestrationPanelProps) {
  const orchModelBtnRef = useRef<HTMLButtonElement | null>(null);
  const workerBtnRefs = useRef<Record<string, HTMLButtonElement | null>>({});

  const [profiles, setProfiles] = useState<AgentRoleProfile[]>([]);
  const [providers, setProviders] = useState<ProviderRegistryEntry[]>([]);
  const [pickerTarget, setPickerTarget] = useState<string | null>(null); // "orchestrator" | workerId
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadData = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [profs, provs] = await Promise.all([
        alphaIpc.listAgentProfiles(),
        alphaIpc.listProvidersRegistry(),
      ]);
      setProfiles(profs);
      setProviders(provs);
    } catch {
      // keep existing state cleanly
    }
  }, []);

  useEffect(() => {
    if (!open) {
      setPickerTarget(null);
      return;
    }
    setError(null);
    void loadData();
  }, [open, loadData]);

  const persist = async (next: OrchestrationConfig) => {
    onConfigChange(next);
    if (!isTauriRuntime()) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await alphaIpc.saveOrchestrationConfig(next);
      onConfigChange(saved);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const workers = useMemo(
    () => PRESET_WORKERS[config.preset] ?? PRESET_WORKERS.standard,
    [config.preset]
  );

  const effectiveOrchPid = config.orchestrator_provider_id || fallbackProviderId;
  const effectiveOrchModel = config.orchestrator_model_id || fallbackModel;

  const runningRun = activeExecutions.find((e) => !isTerminalExecutionStatus(e.status)) ?? null;

  const findProfile = (id: string, role: string) =>
    profiles.find((p) => p.id === id || p.role === role);

  const handleWorkerModelPick = async (workerId: string, role: string, providerId: string, model: string) => {
    if (!isTauriRuntime()) return;
    const existing = findProfile(workerId, role);
    const updated: AgentRoleProfile = existing
      ? { ...existing, provider: providerId, model }
      : {
          id: workerId,
          name: workerId.charAt(0).toUpperCase() + workerId.slice(1),
          role,
          provider: providerId,
          model,
          api_key_ref: null,
          temperature: 0.2,
          context_budget: 64000,
          output_budget: 4096,
          tool_permissions: ["read_file", "list_dir", "search_files"],
          mcp_permissions: [],
          max_retries: 2,
          fallback_models: [],
        };
    try {
      const list = await alphaIpc.saveAgentProfile(updated);
      setProfiles(list);
      if (config.assignment_mode === "single") {
        await persist({ ...config, assignment_mode: "per_agent" });
      }
    } catch (err) {
      setError(String(err));
    }
  };

  const toggleWorkerDisabled = (id: string) => {
    const disabled = new Set(config.disabled_agent_ids);
    if (disabled.has(id)) disabled.delete(id);
    else disabled.add(id);
    void persist({ ...config, disabled_agent_ids: Array.from(disabled) });
  };

  const activeWorkerAnchor = useMemo(
    () => ({
      current:
        pickerTarget === "orchestrator"
          ? orchModelBtnRef.current
          : pickerTarget
            ? workerBtnRefs.current[pickerTarget] ?? null
            : null,
    }),
    [pickerTarget]
  );

  const activePickerMeta = useMemo(() => {
    if (!pickerTarget) return null;
    if (pickerTarget === "orchestrator") {
      return {
        label: "Orchestrator model",
        providerId: config.orchestrator_provider_id ?? fallbackProviderId,
        model: config.orchestrator_model_id ?? fallbackModel,
      };
    }
    const w = workers.find((x) => x.id === pickerTarget);
    const prof = w ? findProfile(w.id, w.role) : undefined;
    return {
      label: w ? `${w.label} agent model` : "Worker model",
      providerId: prof?.provider ?? effectiveOrchPid,
      model: prof?.model ?? effectiveOrchModel,
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pickerTarget, config, fallbackProviderId, fallbackModel, workers, profiles, effectiveOrchPid, effectiveOrchModel]);

  return (
    <>
      <ContextualPopover
        open={open}
        anchorRef={anchorRef}
        width={420}
        maxHeight={540}
        align="right"
        placement="top"
        label="Orchestration controls"
        onClose={onClose}
      >
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          {/* Header */}
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3.5 py-2.5">
            <div className="flex items-center gap-2">
              <Layers className="h-3.5 w-3.5 text-[var(--text-primary)]" aria-hidden="true" />
              <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
                Orchestration
              </span>
              {saving && (
                <span className="font-mono text-[10px] text-[var(--text-tertiary)]">Saving…</span>
              )}
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                role="switch"
                aria-checked={multiAgentEnabled}
                onClick={() => onMultiAgentChange(!multiAgentEnabled)}
                className={cn(
                  "inline-flex h-6 items-center gap-1.5 rounded-[var(--radius-xs)] border px-2 font-mono text-[10px] cursor-pointer transition-colors",
                  multiAgentEnabled
                    ? "border-[var(--text-primary)] bg-[var(--text-primary)] text-[var(--bg-app)]"
                    : "border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {multiAgentEnabled ? "Multi-agent ON" : "Single-turn"}
              </button>
              <button
                type="button"
                onClick={() => onClose(true)}
                aria-label="Close orchestration controls"
                className="rounded p-0.5 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto px-3.5 py-3 space-y-4 text-[12px]">
            {/* Orchestrator Model */}
            <section className="space-y-1.5">
              <div className="flex items-center justify-between">
                <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                  Orchestrator model
                </span>
                {config.orchestrator_model_id && (
                  <button
                    type="button"
                    onClick={() =>
                      void persist({
                        ...config,
                        orchestrator_provider_id: null,
                        orchestrator_model_id: null,
                      })
                    }
                    className="font-mono text-[10px] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] underline underline-offset-2 cursor-pointer"
                  >
                    Follow chat model
                  </button>
                )}
              </div>
              <button
                ref={orchModelBtnRef}
                type="button"
                onClick={() => setPickerTarget("orchestrator")}
                className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer transition-colors"
              >
                <span className="flex min-w-0 items-center gap-2">
                  <Cpu className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
                  <span className="truncate font-mono text-[11.5px] text-[var(--text-primary)]">
                    {effectiveOrchModel
                      ? `${effectiveOrchPid ? `${effectiveOrchPid} / ` : ""}${effectiveOrchModel}`
                      : "Select orchestrator model"}
                  </span>
                </span>
                <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
                  Change
                </span>
              </button>
              <p className="text-[11px] leading-[1.4] text-[var(--text-tertiary)]">
                Plans tasks, delegates to active workers, evaluates results, and synthesizes the final response.
              </p>
            </section>

            {/* Preset */}
            <section className="space-y-1.5">
              <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                Team preset
              </span>
              <div className="grid grid-cols-3 gap-1.5">
                {PRESETS.map((p) => {
                  const active = config.preset === p.id;
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => void persist({ ...config, preset: p.id })}
                      className={cn(
                        "rounded-[var(--radius-sm)] border px-2.5 py-2 text-left cursor-pointer transition-colors",
                        active
                          ? "border-[var(--text-primary)] bg-[var(--bg-elevated)]"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      <span className="block text-[11.5px] font-medium text-[var(--text-primary)]">
                        {p.label}
                      </span>
                      <span className="mt-0.5 block text-[10px] leading-[1.3] text-[var(--text-tertiary)]">
                        {p.desc}
                      </span>
                    </button>
                  );
                })}
              </div>
            </section>

            {/* Assignment Mode */}
            <section className="space-y-1.5">
              <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                Model assignment mode
              </span>
              <div className="grid grid-cols-3 gap-1.5">
                {ASSIGNMENT_MODES.map((m) => {
                  const active = config.assignment_mode === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => void persist({ ...config, assignment_mode: m.id })}
                      className={cn(
                        "rounded-[var(--radius-sm)] border px-2 py-1.5 text-center cursor-pointer transition-colors",
                        active
                          ? "border-[var(--text-primary)] bg-[var(--bg-elevated)] text-[var(--text-primary)] font-medium"
                          : "border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      <span className="block text-[11px]">{m.label}</span>
                    </button>
                  );
                })}
              </div>
            </section>

            {/* Worker Agent Assignments */}
            <section className="space-y-1.5">
              <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                Workers ({workers.filter((w) => !config.disabled_agent_ids.includes(w.id)).length}/{workers.length} active)
              </span>
              <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                {workers.map((w) => {
                  const disabled = config.disabled_agent_ids.includes(w.id);
                  const prof = findProfile(w.id, w.role);
                  const usesOrch = config.assignment_mode === "single";
                  const shownPid = usesOrch ? effectiveOrchPid : prof?.provider || effectiveOrchPid;
                  const shownModel = usesOrch ? effectiveOrchModel : prof?.model || effectiveOrchModel;
                  return (
                    <div
                      key={w.id}
                      className={cn(
                        "flex items-center justify-between gap-2 px-2.5 py-2",
                        disabled && "opacity-50"
                      )}
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <input
                          type="checkbox"
                          checked={!disabled}
                          onChange={() => toggleWorkerDisabled(w.id)}
                          aria-label={`Enable ${w.label} agent`}
                          className="h-3.5 w-3.5 shrink-0 accent-[var(--text-primary)] cursor-pointer"
                        />
                        <div className="min-w-0">
                          <span className="block text-[12px] font-medium text-[var(--text-primary)]">
                            {w.label}
                          </span>
                          <span className="block font-mono text-[9.5px] text-[var(--text-tertiary)]">
                            depends on orchestrator-plan
                          </span>
                        </div>
                      </div>

                      <button
                        ref={(el) => {
                          workerBtnRefs.current[w.id] = el;
                        }}
                        type="button"
                        disabled={disabled}
                        onClick={() => setPickerTarget(w.id)}
                        className="max-w-[185px] truncate rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-composer)] px-2 py-1 font-mono text-[10px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed cursor-pointer"
                        title={usesOrch ? "Follows orchestrator (Single mode)" : `Assign model for ${w.label}`}
                      >
                        {shownPid ? `${shownPid}/` : ""}
                        {shownModel || "unset"}
                      </button>
                    </div>
                  );
                })}
              </div>
            </section>

            {/* Live Execution Stop Shortcut */}
            {runningRun && onStopExecution && (
              <div className="flex items-center justify-between rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] px-3 py-2">
                <div className="min-w-0">
                  <span className="block text-[11.5px] font-medium text-[var(--text-primary)]">
                    Active: {runningRun.stage_label}
                  </span>
                  <span className="block truncate font-mono text-[10px] text-[var(--text-tertiary)]">
                    {runningRun.provider_id}/{runningRun.model_id}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => onStopExecution(runningRun.id)}
                  className="inline-flex h-6 shrink-0 items-center gap-1 rounded-[var(--radius-xs)] bg-[var(--text-primary)] px-2 font-mono text-[10px] text-[var(--bg-app)] cursor-pointer"
                >
                  <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                  Stop
                </button>
              </div>
            )}

            {error && (
              <p role="alert" className="text-[11px] text-[var(--danger)]">
                {error}
              </p>
            )}
          </div>
        </div>
      </ContextualPopover>

      {/* Nested Model Selector for Orchestrator or Individual Worker */}
      {pickerTarget && activePickerMeta && (
        <ModelSelector
          open={true}
          anchorRef={activeWorkerAnchor}
          selectedProviderId={activePickerMeta.providerId}
          selectedModel={activePickerMeta.model}
          providersFallback={providers}
          title={activePickerMeta.label}
          width={560}
          maxHeight={440}
          align="right"
          placement="top"
          onSelect={(sel) => {
            if (!sel) {
              if (pickerTarget === "orchestrator") {
                void persist({
                  ...config,
                  orchestrator_provider_id: null,
                  orchestrator_model_id: null,
                });
              }
              return;
            }
            if (pickerTarget === "orchestrator") {
              void persist({
                ...config,
                orchestrator_provider_id: sel.providerId,
                orchestrator_model_id: sel.model,
              });
            } else {
              const w = workers.find((x) => x.id === pickerTarget);
              if (w) {
                void handleWorkerModelPick(w.id, w.role, sel.providerId, sel.model);
              }
            }
          }}
          onClose={() => setPickerTarget(null)}
          onOpenSettings={() => {
            setPickerTarget(null);
            onClose(false);
            onOpenSettings();
          }}
        />
      )}
    </>
  );
}
