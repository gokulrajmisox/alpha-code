import { useMemo, useRef, useState } from "react";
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
import { Button, EmptyState, PageHeader, Panel, Select, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import type { ActivityEventType } from "../lib/types";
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
  const { activity, refreshActivity } = useAppStore();
  const [projectFilter, setProjectFilter] = useState("all");
  const [agentFilter, setAgentFilter] = useState("all");
  const [typeFilter, setTypeFilter] = useState("all");
  const parentRef = useRef<HTMLDivElement | null>(null);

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
    estimateSize: () => 74,
    overscan: 8,
  });

  return (
    <div className="mx-auto max-w-5xl px-6 py-8">
      <PageHeader
        eyebrow="Timeline"
        title="Activity"
        description="Chronological record of real workspace actions, agent progress, checks, and recovery events."
        actions={
          <Button variant="secondary" size="sm" onClick={() => void refreshActivity()}>
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            Refresh
          </Button>
        }
      />

      {/* Filters */}
      <div className="mb-5 flex flex-wrap gap-2">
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
          icon={<Activity className="h-5 w-5" aria-hidden="true" />}
          title="No activity recorded yet"
          description="Events appear here automatically as you import projects, run checks, or start agents."
        />
      ) : (
        <Panel className="overflow-hidden">
          <div ref={parentRef} className="max-h-[640px] overflow-y-auto px-4">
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
                    className="flex items-start justify-between gap-4 border-b border-[var(--border-subtle)] py-3.5"
                  >
                    <div className="flex min-w-0 items-start gap-3">
                      <span className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]">
                        <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                      </span>
                      <div className="min-w-0">
                        <p className="truncate text-[13.5px] font-medium text-[var(--text-primary)]">{ev.title}</p>
                        <p className="mt-0.5 line-clamp-1 text-[12.5px] text-[var(--text-secondary)]">{ev.detail}</p>
                        <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--text-tertiary)]">
                          {ev.project_name && <span>{ev.project_name}</span>}
                          {ev.agent_label && <span>· {ev.agent_label}</span>}
                          {ev.severity !== "info" && <StatusBadge tone={tone} dot={false}>{ev.severity}</StatusBadge>}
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
        </Panel>
      )}
    </div>
  );
}
