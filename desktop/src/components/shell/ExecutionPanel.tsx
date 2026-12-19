import { useEffect, useState } from "react";
import {
  Activity,
  AlertCircle,
  ArrowRight,
  ChevronDown,
  ChevronRight,
  Clock,
  Info,
  RotateCcw,
  Square,
} from "lucide-react";
import { LatticeLoader } from "../react-bits";
import { Button, StatusBadge } from "../ui";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { ExecutionDetail, ExecutionRecord } from "../../lib/types";
import { isTerminalExecutionStatus } from "../../lib/types";
import { formatNumber } from "../../lib/utils";

function toneForStatus(status: ExecutionRecord["status"]): "neutral" | "success" | "warning" | "error" {
  switch (status) {
    case "COMPLETED":
      return "success";
    case "FAILED":
    case "TIMED_OUT":
      return "error";
    case "CANCELLED":
    case "BUDGET_EXCEEDED":
      return "warning";
    default:
      return "neutral";
  }
}

function ElapsedTicker({ startedAt, completedAt }: { startedAt: string | null; completedAt: string | null }) {
  const [now, setNow] = useState(() => Date.now());
  const isLive = Boolean(startedAt && !completedAt);

  useEffect(() => {
    if (!isLive) return;
    const id = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(id);
  }, [isLive]);

  if (!startedAt) return null;
  const startMs = Date.parse(startedAt);
  const endMs = completedAt ? Date.parse(completedAt) : now;
  if (Number.isNaN(startMs) || Number.isNaN(endMs)) return null;
  const secs = Math.max(0, (endMs - startMs) / 1000);
  return <span className="font-mono text-[11px] text-[var(--text-tertiary)]">{secs.toFixed(1)}s</span>;
}

interface ExecutionCardProps {
  execution: ExecutionRecord;
  onStop: (id: string) => void;
  onRetry: (id: string) => void;
  onContinue: (id: string) => void;
  onViewActivity: (id: string) => void;
}

function ExecutionItem({ execution, onStop, onRetry, onContinue, onViewActivity }: ExecutionCardProps) {
  const { executionEvents } = useAppStore();
  const [showDetails, setShowDetails] = useState(false);
  const [detail, setDetail] = useState<ExecutionDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);

  const terminal = isTerminalExecutionStatus(execution.status);
  const liveEvents = executionEvents[execution.id] ?? [];
  const toolEvents = liveEvents.filter((e) => e.event_type.startsWith("execution.tool."));

  const toggleDetails = async () => {
    const next = !showDetails;
    setShowDetails(next);
    if (next && isTauriRuntime()) {
      setLoadingDetail(true);
      try {
        const snap = await alphaIpc.getExecutionDetail(execution.id);
        setDetail(snap);
      } catch {
        setDetail(null);
      } finally {
        setLoadingDetail(false);
      }
    }
  };

  return (
    <article
      className="border-t border-[var(--border-subtle)] py-5 first:border-t-0"
      aria-label={`Execution ${execution.status}`}
    >
      {/* Prompt Header */}
      <div className="mb-3 flex items-start justify-between gap-4">
        <div className="min-w-0">
          <p className="text-[14px] font-medium leading-[1.45] text-[var(--text-primary)] whitespace-pre-wrap break-words">
            {execution.prompt}
          </p>
          <div className="mt-1.5 flex flex-wrap items-center gap-2 font-mono text-[10.5px] text-[var(--text-tertiary)]">
            <span>{execution.id}</span>
            {execution.agent_role && <span>· {execution.agent_role}</span>}
            {execution.model_id && <span>· {execution.model_id}</span>}
            {execution.metrics.input_tokens + execution.metrics.output_tokens > 0 && (
              <span>
                · {formatNumber(execution.metrics.input_tokens)} in / {formatNumber(execution.metrics.output_tokens)} out
              </span>
            )}
            <ElapsedTicker startedAt={execution.started_at ?? execution.created_at} completedAt={execution.completed_at} />
          </div>
        </div>
        <StatusBadge tone={toneForStatus(execution.status)} dot>
          {execution.status}
        </StatusBadge>
      </div>

      {/* Live Backend-Confirmed Progress */}
      {!terminal && (
        <div className="mb-3 flex flex-wrap items-center gap-3">
          <LatticeLoader
            status="working"
            label={execution.stage_label || "Running..."}
            pattern="orbit"
            cellSize={4}
            gap={1.5}
            fontSize={12}
            color="var(--text-body)"
            dotColor="var(--accent)"
          />
          {toolEvents.length > 0 && (
            <span className="font-mono text-[11px] text-[var(--text-secondary)]">
              Last tool: {String(toolEvents[toolEvents.length - 1].payload?.tool_name ?? "tool")}
            </span>
          )}
        </div>
      )}

      {/* Warnings */}
      {execution.warnings.length > 0 && (
        <div className="mb-3 space-y-1 border-l-2 border-[var(--border)] pl-3 text-[12px] text-[var(--text-secondary)]">
          {execution.warnings.map((w, i) => (
            <p key={i}>{w}</p>
          ))}
        </div>
      )}

      {/* Error */}
      {execution.error_message && (
        <div
          role="alert"
          className="mb-3 flex items-start gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2.5 text-[12.5px] leading-[1.45] text-[var(--text-body)]"
        >
          <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--error)]" aria-hidden="true" />
          <span className="whitespace-pre-wrap break-words">{execution.error_message}</span>
        </div>
      )}

      {/* Output Stream / Final Answer */}
      {execution.output_text && (
        <div className="mb-3 whitespace-pre-wrap break-words text-[13.5px] leading-[1.6] text-[var(--text-body)]">
          {execution.output_text}
        </div>
      )}

      {/* Controls */}
      <div className="flex flex-wrap items-center gap-2 pt-1">
        {!terminal ? (
          <Button variant="secondary" size="sm" onClick={() => onStop(execution.id)}>
            <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
            Stop
          </Button>
        ) : (
          <>
            <Button variant="secondary" size="sm" onClick={() => onRetry(execution.id)}>
              <RotateCcw className="h-3 w-3" aria-hidden="true" />
              Retry
            </Button>
            <Button variant="ghost" size="sm" onClick={() => onContinue(execution.id)}>
              <ArrowRight className="h-3 w-3" aria-hidden="true" />
              Continue
            </Button>
          </>
        )}
        <Button variant="ghost" size="sm" onClick={() => onViewActivity(execution.id)}>
          <Activity className="h-3 w-3" aria-hidden="true" />
          View Activity
        </Button>
        <Button variant="ghost" size="sm" onClick={() => void toggleDetails()}>
          {showDetails ? (
            <ChevronDown className="h-3 w-3" aria-hidden="true" />
          ) : (
            <ChevronRight className="h-3 w-3" aria-hidden="true" />
          )}
          <Info className="h-3 w-3" aria-hidden="true" />
          View Details
        </Button>
      </div>

      {/* Expandable Details Drawer */}
      {showDetails && (
        <div className="mt-3 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-[11.5px]">
          <dl className="grid grid-cols-2 gap-x-6 gap-y-1.5 sm:grid-cols-4">
            <div>
              <dt className="text-[var(--text-tertiary)]">Provider</dt>
              <dd className="font-mono text-[var(--text-primary)]">{execution.provider_id ?? "—"}</dd>
            </div>
            <div>
              <dt className="text-[var(--text-tertiary)]">Model</dt>
              <dd className="font-mono text-[var(--text-primary)]">{execution.model_id ?? "—"}</dd>
            </div>
            <div>
              <dt className="text-[var(--text-tertiary)]">Iterations / Tools</dt>
              <dd className="font-mono text-[var(--text-primary)]">
                {execution.metrics.iterations} / {execution.metrics.tool_calls}
              </dd>
            </div>
            <div>
              <dt className="text-[var(--text-tertiary)]">Duration</dt>
              <dd className="font-mono text-[var(--text-primary)] flex items-center gap-1">
                <Clock className="h-3 w-3 text-[var(--text-tertiary)]" aria-hidden="true" />
                {(execution.metrics.elapsed_ms / 1000).toFixed(2)}s
              </dd>
            </div>
          </dl>

          {loadingDetail && (
            <p className="mt-2 font-mono text-[11px] text-[var(--text-tertiary)]">Loading persisted events…</p>
          )}

          {detail && detail.agents.length > 0 && (
            <div className="mt-3 border-t border-[var(--border-subtle)] pt-2">
              <p className="mb-1.5 font-mono text-[10.5px] uppercase tracking-wide text-[var(--text-tertiary)]">
                Child Agents
              </p>
              <div className="space-y-1">
                {detail.agents.map((ag) => (
                  <div key={ag.id} className="flex items-center justify-between gap-2 font-mono text-[11px]">
                    <span className="text-[var(--text-primary)]">
                      {ag.role} · {ag.provider_id}/{ag.model_id}
                    </span>
                    <StatusBadge tone={toneForStatus(ag.status)}>{ag.status}</StatusBadge>
                  </div>
                ))}
              </div>
            </div>
          )}

          {((detail?.events.length ?? 0) > 0 || liveEvents.length > 0) && (
            <div className="mt-3 border-t border-[var(--border-subtle)] pt-2">
              <p className="mb-1.5 font-mono text-[10.5px] uppercase tracking-wide text-[var(--text-tertiary)]">
                Event Timeline
              </p>
              <div className="max-h-40 space-y-1 overflow-y-auto font-mono text-[10.5px] text-[var(--text-secondary)]">
                {(detail?.events ?? liveEvents).slice(-40).map((ev) => (
                  <div key={`${ev.execution_id}-${ev.sequence_number}`} className="flex items-baseline justify-between gap-2">
                    <span className="truncate">
                      #{ev.sequence_number} {ev.event_type}
                    </span>
                    <span className="shrink-0 text-[var(--text-tertiary)]">
                      {new Date(ev.timestamp).toLocaleTimeString()}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </article>
  );
}

interface ExecutionPanelProps {
  executions: ExecutionRecord[];
  onStop: (id: string) => void;
  onRetry: (id: string) => void;
  onContinue: (id: string) => void;
  onViewActivity: (id: string) => void;
}

export function ExecutionPanel({
  executions,
  onStop,
  onRetry,
  onContinue,
  onViewActivity,
}: ExecutionPanelProps) {
  if (executions.length === 0) return null;
  // Chronological order inside the conversation view (oldest -> newest).
  const ordered = executions.slice().reverse();
  return (
    <section aria-label="Conversation executions" className="mt-6 border-t border-[var(--border)] pt-2">
      {ordered.map((ex) => (
        <ExecutionItem
          key={ex.id}
          execution={ex}
          onStop={onStop}
          onRetry={onRetry}
          onContinue={onContinue}
          onViewActivity={onViewActivity}
        />
      ))}
    </section>
  );
}
