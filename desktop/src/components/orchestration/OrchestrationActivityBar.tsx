import { Layers, Square } from "lucide-react";
import type { ExecutionRecord, OrchestrationConfig } from "../../lib/types";
import { isTerminalExecutionStatus } from "../../lib/types";

export interface OrchestrationActivityBarProps {
  config: OrchestrationConfig;
  multiAgentEnabled: boolean;
  executions: ExecutionRecord[];
  onStop?: (executionId: string) => void;
  onOpenOrchestration?: () => void;
}

/**
 * Restrained inline orchestration telemetry bar.
 * Displays ONLY real backend execution records and active orchestration configuration.
 */
export function OrchestrationActivityBar({
  config,
  multiAgentEnabled,
  executions,
  onStop,
  onOpenOrchestration,
}: OrchestrationActivityBarProps) {
  const activeRun = executions.find((e) => !isTerminalExecutionStatus(e.status)) ?? null;
  if (!multiAgentEnabled && !activeRun) return null;

  const orchLabel = config.orchestrator_model_id
    ? `${config.orchestrator_provider_id ? `${config.orchestrator_provider_id}/` : ""}${config.orchestrator_model_id}`
    : activeRun
      ? `${activeRun.provider_id}/${activeRun.model_id}`
      : "Follows chat model";

  return (
    <div
      role="status"
      aria-live="polite"
      className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px]"
    >
      <div className="flex min-w-0 items-center gap-2">
        <Layers className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
        <span className="font-mono text-[10.5px] text-[var(--text-primary)] truncate">
          {activeRun ? activeRun.stage_label || activeRun.status : `Multi-agent (${config.preset})`}
        </span>
        <span className="hidden sm:inline font-mono text-[10px] text-[var(--text-tertiary)] truncate">
          · Orchestrator: {orchLabel}
        </span>
        <span className="hidden md:inline font-mono text-[10px] text-[var(--text-tertiary)]">
          · {config.assignment_mode === "single" ? "single model" : config.assignment_mode === "per_agent" ? "per-agent models" : "auto"}
        </span>
      </div>

      <div className="flex shrink-0 items-center gap-2">
        {onOpenOrchestration && (
          <button
            type="button"
            onClick={onOpenOrchestration}
            className="font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] underline underline-offset-2 cursor-pointer"
          >
            Configure
          </button>
        )}
        {activeRun && onStop && (
          <button
            type="button"
            onClick={() => onStop(activeRun.id)}
            className="inline-flex h-5 items-center gap-1 rounded-[var(--radius-xs)] bg-[var(--text-primary)] px-2 font-mono text-[10px] text-[var(--bg-app)] cursor-pointer"
          >
            <Square className="h-2 w-2 fill-current" aria-hidden="true" />
            Stop
          </button>
        )}
      </div>
    </div>
  );
}
