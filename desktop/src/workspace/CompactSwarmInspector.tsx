import { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Loader2,
  Square,
  Users,
  XCircle,
} from "lucide-react";
import type { SwarmOrchestratorRun } from "../lib/types";
import { cn } from "../lib/utils";

interface CompactSwarmInspectorProps {
  run: SwarmOrchestratorRun;
  onCancel: (runId: string) => void;
  onOpenAccess: () => void;
}

export function CompactSwarmInspector({
  run,
  onCancel,
  onOpenAccess,
}: CompactSwarmInspectorProps) {
  const [expanded, setExpanded] = useState(true);
  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(null);

  const isActive =
    run.status === "planning" || run.status === "running" || run.status === "reviewing";
  const doneCount = run.tasks.filter((t) => t.status === "completed").length;
  const activeTask = run.tasks.find((t) => t.id === selectedTaskId) ?? null;

  return (
    <section
      aria-label="Alpha Swarm activity inspector"
      className="border border-[var(--border-strong)] bg-[var(--bg-surface)]"
    >
      {/* Compact Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3.5 py-2">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
        >
          {expanded ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
          )}
          <Users className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
          <span className="text-[12px] font-semibold text-[var(--text-primary)]">
            Alpha Swarm (Orchestrator)
          </span>
          <span className="border border-[var(--accent-border)] bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[9.5px] font-semibold uppercase text-[var(--accent)]">
            {run.status}
          </span>
          <span className="hidden font-mono text-[10.5px] text-[var(--text-secondary)] sm:inline">
            {doneCount}/{run.tasks.length} tasks · {run.connected_agents.length} agents ·{" "}
            {run.inherited_preset.replace(/_/g, " ")}
          </span>
        </button>

        <div className="flex items-center gap-1.5">
          <button type="button" onClick={onOpenAccess} className="btn-tertiary btn-sm font-mono text-[10px]">
            Policy
          </button>
          {isActive && (
            <button
              type="button"
              onClick={() => onCancel(run.run_id)}
              className="btn-secondary btn-sm border-[var(--error)] text-[var(--error)]"
            >
              <Square className="h-2.5 w-2.5 fill-current" />
              Stop
            </button>
          )}
        </div>
      </div>

      {expanded && (
        <div className="space-y-2.5 p-3">
          {/* Task Graph Grid */}
          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {run.tasks.map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => setSelectedTaskId(selectedTaskId === t.id ? null : t.id)}
                className={cn(
                  "flex flex-col gap-1 border px-2.5 py-2 text-left transition-colors cursor-pointer",
                  selectedTaskId === t.id
                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]"
                )}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="flex min-w-0 items-center gap-1.5">
                    {t.status === "running" || t.status === "retrying" ? (
                      <Loader2 className="h-3 w-3 shrink-0 animate-spin text-[var(--accent)]" />
                    ) : t.status === "completed" ? (
                      <CheckCircle2 className="h-3 w-3 shrink-0 text-[var(--success)]" />
                    ) : t.status === "failed" || t.status === "cancelled" ? (
                      <XCircle className="h-3 w-3 shrink-0 text-[var(--error)]" />
                    ) : (
                      <span className="h-2 w-2 shrink-0 bg-[var(--border-strong)]" />
                    )}
                    <span className="truncate text-[11.5px] font-semibold text-[var(--text-primary)]">
                      {t.title}
                    </span>
                  </span>
                  <span className="shrink-0 font-mono text-[9.5px] uppercase text-[var(--text-secondary)]">
                    {t.role}
                  </span>
                </div>
                <div className="flex items-center justify-between font-mono text-[10px] text-[var(--text-secondary)]">
                  <span>{t.assigned_agent_name}</span>
                  <span>{t.effective_preset}</span>
                </div>
              </button>
            ))}
          </div>

          {/* File Lease Conflicts */}
          {run.file_conflicts.length > 0 && (
            <div className="border border-[var(--warning)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11px]">
              <div className="flex items-center gap-1.5 font-semibold text-[var(--warning)]">
                <AlertTriangle className="h-3.5 w-3.5" />
                {run.file_conflicts.length} file conflict(s) detected & serialized
              </div>
              {run.file_conflicts.map((c, idx) => (
                <div key={idx} className="mt-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                  {c.path}: {c.holder_task_id} ↔ {c.contender_task_id}
                </div>
              ))}
            </div>
          )}

          {/* Selected Task Output Detail */}
          {activeTask && (activeTask.output_preview || activeTask.error) && (
            <div className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
              <div className="mb-1 flex items-center justify-between">
                <span className="type-eyebrow">
                  {activeTask.assigned_agent_name} — {activeTask.role}
                </span>
                <span className="font-mono text-[10px] uppercase text-[var(--text-secondary)]">
                  {activeTask.status}
                </span>
              </div>
              <pre
                className={cn(
                  "max-h-40 overflow-auto whitespace-pre-wrap font-mono text-[10.5px] leading-[1.5]",
                  activeTask.error ? "text-[var(--error)]" : "text-[var(--text-primary)]"
                )}
              >
                {activeTask.error || activeTask.output_preview}
              </pre>
            </div>
          )}

          {/* Final Execution Summary */}
          {run.final_summary && (
            <div className="border-t border-[var(--border-subtle)] pt-2">
              <div className="type-eyebrow mb-1">Final Summary</div>
              <div className="max-h-48 overflow-auto whitespace-pre-wrap text-[12px] leading-[1.55] text-[var(--text-primary)]">
                {run.final_summary}
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
