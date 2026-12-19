import { useState } from "react";
import { Download, Search, Trash2 } from "lucide-react";
import type { VisionTimelineEntry } from "../../lib/types";
import { cn } from "../../lib/utils";
import { Button, Select } from "../ui";

interface ExecutionTimelineProps {
  entries: VisionTimelineEntry[];
  query: string;
  modeFilter: string;
  statusFilter: string;
  onQueryChange: (q: string) => void;
  onModeFilterChange: (m: string) => void;
  onStatusFilterChange: (s: string) => void;
  onClear: () => void;
  onRetryInstruction?: (entry: VisionTimelineEntry) => void;
}

/**
 * Searchable, filterable, exportable persistent ALPHA VISION execution timeline.
 * Renders only real backend records from `vision-timeline.json`.
 */
export function ExecutionTimeline({
  entries,
  query,
  modeFilter,
  statusFilter,
  onQueryChange,
  onModeFilterChange,
  onStatusFilterChange,
  onClear,
  onRetryInstruction,
}: ExecutionTimelineProps) {
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const handleExport = () => {
    const blob = new Blob([JSON.stringify(entries, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `alpha-vision-timeline-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="space-y-2">
        <div className="relative">
          <Search
            className="pointer-events-none absolute left-2.5 top-1/2 h-3 w-3 -translate-y-1/2 text-[var(--text-tertiary)]"
            aria-hidden="true"
          />
          <input
            type="text"
            value={query}
            onChange={(e) => onQueryChange(e.target.value)}
            placeholder="Search instructions, apps, errors…"
            aria-label="Search vision execution timeline"
            className="h-7 w-full rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-input)] pl-7 pr-2 text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
          />
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <Select
            aria-label="Filter timeline by mode"
            value={modeFilter}
            onChange={(e) => onModeFilterChange(e.target.value)}
            className="h-7 flex-1 text-[11px]"
          >
            <option value="all">All modes</option>
            <option value="guide">Guide</option>
            <option value="dry_run">Dry Run</option>
            <option value="act">Act</option>
            <option value="background">Background</option>
          </Select>
          <Select
            aria-label="Filter timeline by status"
            value={statusFilter}
            onChange={(e) => onStatusFilterChange(e.target.value)}
            className="h-7 flex-1 text-[11px]"
          >
            <option value="all">All statuses</option>
            <option value="completed">Completed</option>
            <option value="plan_ready">Plan ready</option>
            <option value="error">Error</option>
            <option value="capability_mismatch">Capability mismatch</option>
            <option value="ambiguous">Ambiguous</option>
          </Select>
        </div>
        <div className="flex items-center justify-between text-[11px] text-[var(--text-tertiary)]">
          <span className="font-mono">{entries.length} recorded</span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={entries.length === 0}
              onClick={handleExport}
              className="inline-flex items-center gap-1 hover:text-[var(--text-primary)] disabled:opacity-40 cursor-pointer"
            >
              <Download className="h-3 w-3" aria-hidden="true" />
              Export
            </button>
            <button
              type="button"
              disabled={entries.length === 0}
              onClick={onClear}
              className="inline-flex items-center gap-1 hover:text-[var(--error)] disabled:opacity-40 cursor-pointer"
            >
              <Trash2 className="h-3 w-3" aria-hidden="true" />
              Clear
            </button>
          </div>
        </div>
      </div>

      {entries.length === 0 ? (
        <p className="py-8 text-center text-[12px] text-[var(--text-tertiary)]">
          No desktop executions recorded yet.
        </p>
      ) : (
        <ul className="min-h-0 flex-1 divide-y divide-[var(--border-subtle)] overflow-y-auto pr-1">
          {entries.map((entry) => {
            const expanded = selectedId === entry.id;
            return (
              <li key={entry.id} className="py-2.5">
                <button
                  type="button"
                  onClick={() => setSelectedId(expanded ? null : entry.id)}
                  className="w-full text-left space-y-1 cursor-pointer"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono text-[10px] uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                      {entry.mode} · {entry.stage}
                    </span>
                    <span
                      className={cn(
                        "font-mono text-[10px]",
                        entry.status === "error"
                          ? "text-[var(--error)]"
                          : entry.status === "completed"
                            ? "text-[var(--success)]"
                            : entry.status === "capability_mismatch" || entry.status === "ambiguous"
                              ? "text-[var(--warning)]"
                              : "text-[var(--text-tertiary)]"
                      )}
                    >
                      {entry.status}
                    </span>
                  </div>
                  <p className="text-[12px] font-medium text-[var(--text-primary)] line-clamp-2">
                    {entry.instruction}
                  </p>
                  <p className="font-mono text-[10px] text-[var(--text-tertiary)]">
                    {new Date(entry.timestamp_ms).toLocaleTimeString()} · {entry.duration_ms}ms
                    {entry.model_id ? ` · ${entry.model_id}` : ""}
                  </p>
                </button>
                {expanded && (
                  <div className="mt-2 space-y-1.5 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-[11.5px]">
                    <p className="text-[var(--text-secondary)] whitespace-pre-wrap">{entry.summary}</p>
                    {entry.active_window && (
                      <p className="font-mono text-[10px] text-[var(--text-tertiary)]">
                        Window: {entry.active_window}
                      </p>
                    )}
                    {entry.verification_result && (
                      <p className="font-mono text-[10px] text-[var(--text-secondary)]">
                        Verification: {entry.verification_result}
                      </p>
                    )}
                    {entry.error && (
                      <p className="text-[var(--error)]">{entry.error}</p>
                    )}
                    {onRetryInstruction && (
                      <div className="pt-1 flex justify-end">
                        <Button size="sm" variant="ghost" onClick={() => onRetryInstruction(entry)}>
                          Reuse instruction
                        </Button>
                      </div>
                    )}
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
