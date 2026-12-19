import { useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Activity,
  AlertCircle,
  Bot,
  CheckCircle2,
  Eye,
  FileCode2,
  Play,
  RefreshCw,
  RotateCcw,
} from "lucide-react";
import { Button, EmptyState, PageHeader, Select, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { humanizeEventType } from "../lib/plain-english";
import type { ActivityEventType, ExecutionDetail } from "../lib/types";
import { formatRelativeTime } from "../lib/utils";

function iconForEvent(type: ActivityEventType) {
  switch (type) {
    case "agent_started":
    case "task_assigned":
      return Bot;
    case "file_modified":
      return FileCode2;
    case "test_executed":
      return Play;
    case "visual_verification":
      return Eye;
    case "task_completed":
      return CheckCircle2;
    case "error":
      return AlertCircle;
    case "recovery":
      return RotateCcw;
    default:
      return Activity;
  }
}

export default function ActivityPage() {
  const {
    activity,
    refreshActivity,
    executions,
    refreshExecutions,
    selectedExecutionId,
    setSelectedExecutionId,
  } = useAppStore();
  const [projectFilter, setProjectFilter] = useState("all");
  const [agentFilter, setAgentFilter] = useState("all");
  const [typeFilter, setTypeFilter] = useState("all");
  const [selectedDetail, setSelectedDetail] = useState<ExecutionDetail | null>(null);
  const parentRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!selectedExecutionId || !isTauriRuntime()) {
      setSelectedDetail(null);
      return;
    }
    let cancelled = false;
    void alphaIpc
      .getExecutionDetail(selectedExecutionId)
      .then((d) => {
        if (!cancelled) setSelectedDetail(d);
      })
      .catch(() => {
        if (!cancelled) setSelectedDetail(null);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedExecutionId]);

  const projectNames = useMemo(
    () => Array.from(new Set(activity.map((a) => a.project_name).filter(Boolean) as string[])),
    [activity]
  );
  const agentNames = useMemo(
    () => Array.from(new Set(activity.map((a) => a.agent_label).filter(Boolean) as string[])),
    [activity]
  );

  const filtered = useMemo(() => {
    return activity.filter((ev) => {
      if (projectFilter !== "all" && ev.project_name !== projectFilter) return false;
      if (agentFilter !== "all" && ev.agent_label !== agentFilter) return false;
      if (typeFilter !== "all" && ev.event_type !== typeFilter) return false;
      return true;
    });
  }, [activity, projectFilter, agentFilter, typeFilter]);

  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 68,
    overscan: 8,
  });

  return (
    <div className="mx-auto max-w-[1040px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="Ledger"
        title="Activity"
        description="Chronological log of workspace actions, agent assignments, checks, and recovery events."
        actions={
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              void refreshActivity();
              void refreshExecutions();
            }}
          >
            <RefreshCw className="h-3 w-3" aria-hidden="true" />
            Refresh
          </Button>
        }
      />

      {/* Persisted Execution Runs Timeline */}
      {executions.length > 0 && (
        <section className="mb-8 border-t border-[var(--border)] pt-4" aria-label="Execution history">
          <div className="mb-3 flex items-center justify-between">
            <span className="type-eyebrow">Executions ({executions.length})</span>
            {selectedExecutionId && (
              <button
                type="button"
                onClick={() => setSelectedExecutionId(null)}
                className="font-mono text-[11px] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                Clear filter
              </button>
            )}
          </div>
          <div className="max-h-56 divide-y divide-[var(--border-subtle)] overflow-y-auto border-y border-[var(--border-subtle)]">
            {executions.slice(0, 25).map((ex) => {
              const active = ex.id === selectedExecutionId;
              const tone =
                ex.status === "COMPLETED"
                  ? "success"
                  : ex.status === "FAILED" || ex.status === "TIMED_OUT"
                    ? "error"
                    : ex.status === "CANCELLED" || ex.status === "BUDGET_EXCEEDED"
                      ? "warning"
                      : "neutral";
              return (
                <button
                  key={ex.id}
                  type="button"
                  onClick={() => setSelectedExecutionId(active ? null : ex.id)}
                  className={`flex w-full items-center justify-between gap-4 px-2 py-2 text-left transition-colors cursor-pointer ${
                    active ? "bg-[var(--bg-elevated)]" : "hover:bg-[var(--bg-surface)]"
                  }`}
                >
                  <div className="min-w-0">
                    <p className="truncate text-[13px] text-[var(--text-primary)]">{ex.prompt}</p>
                    <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                      {ex.id} · {ex.provider_id ?? "—"} / {ex.model_id ?? "—"} · {ex.metrics.iterations} iter · {ex.metrics.tool_calls} tools
                    </p>
                  </div>
                  <StatusBadge tone={tone} dot>{ex.status}</StatusBadge>
                </button>
              );
            })}
          </div>
          {selectedDetail && (
            <div className="mt-3 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 font-mono text-[11px]">
              <div className="mb-2 flex items-center justify-between text-[var(--text-primary)]">
                <span>Events for {selectedDetail.execution.id}</span>
                <span className="text-[var(--text-tertiary)]">{selectedDetail.events.length} persisted</span>
              </div>
              <div className="max-h-48 space-y-1 overflow-y-auto text-[var(--text-secondary)]">
                {selectedDetail.events.map((ev) => (
                  <div key={`${ev.execution_id}-${ev.sequence_number}`} className="flex items-baseline justify-between gap-3">
                    <span className="truncate">
                      #{ev.sequence_number} {humanizeEventType(ev.event_type)}
                      {ev.agent_id ? ` [${ev.agent_id}]` : ""}
                    </span>
                    <span className="shrink-0 text-[var(--text-tertiary)]">
                      {new Date(ev.timestamp).toLocaleTimeString()}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </section>
      )}

      {/* Minimal Inline Filter Bar */}
      <div className="mb-6 flex flex-wrap gap-2">
        <Select aria-label="Filter by project" value={projectFilter} onChange={(e) => setProjectFilter(e.target.value)}>
          <option value="all">All projects</option>
          {projectNames.map((n) => (
            <option key={n} value={n}>{n}</option>
          ))}
        </Select>
        <Select aria-label="Filter by agent" value={agentFilter} onChange={(e) => setAgentFilter(e.target.value)}>
          <option value="all">All agents</option>
          {agentNames.map((n) => (
            <option key={n} value={n}>{n}</option>
          ))}
        </Select>
        <Select aria-label="Filter by event type" value={typeFilter} onChange={(e) => setTypeFilter(e.target.value)}>
          <option value="all">All events</option>
          <option value="agent_started">Agent started</option>
          <option value="task_assigned">Task assigned</option>
          <option value="file_modified">Files modified</option>
          <option value="test_executed">Tests executed</option>
          <option value="visual_verification">Visual verification</option>
          <option value="task_completed">Completed</option>
          <option value="error">Errors</option>
          <option value="recovery">Recovery</option>
        </Select>
      </div>

      {filtered.length === 0 ? (
        <EmptyState
          icon={<Activity className="h-4 w-4" aria-hidden="true" />}
          title="No activity recorded yet"
          description="Events appear here automatically as you import projects, run checks, or dispatch agents."
        />
      ) : (
        <div className="border-t border-[var(--border)]">
          <div ref={parentRef} className="max-h-[640px] overflow-y-auto">
            <div
              style={{
                height: `${virtualizer.getTotalSize()}px`,
                width: "100%",
                position: "relative",
              }}
            >
              {virtualizer.getVirtualItems().map((row) => {
                const ev = filtered[row.index];
                const Icon = iconForEvent(ev.event_type);
                const tone =
                  ev.severity === "error"
                    ? "error"
                    : ev.severity === "warning"
                      ? "warning"
                      : ev.severity === "success"
                        ? "success"
                        : "neutral";
                return (
                  <div
                    key={ev.id}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      transform: `translateY(${row.start}px)`,
                    }}
                    className="flex items-start justify-between gap-4 border-b border-[var(--border-subtle)] py-3"
                  >
                    <div className="flex min-w-0 items-start gap-3">
                      <Icon className="mt-1 h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                      <div className="min-w-0">
                        <p className="truncate text-[13.5px] font-medium text-[var(--text-primary)]">{ev.title}</p>
                        <p className="mt-0.5 line-clamp-1 text-[12.5px] text-[var(--text-secondary)]">{ev.detail}</p>
                        <div className="mt-1 flex flex-wrap items-center gap-2 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          {ev.project_name && <span>{ev.project_name}</span>}
                          {ev.agent_label && <span>· {ev.agent_label}</span>}
                          {ev.severity !== "info" && <StatusBadge tone={tone} dot>{ev.severity}</StatusBadge>}
                        </div>
                      </div>
                    </div>
                    <span className="shrink-0 font-mono text-[11px] text-[var(--text-tertiary)]">
                      {formatRelativeTime(ev.timestamp)}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
