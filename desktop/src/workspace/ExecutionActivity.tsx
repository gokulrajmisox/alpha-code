import { useMemo, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Loader2,
  X,
} from "lucide-react";
import type { DaemonToolCard } from "../lib/types";
import { cn } from "../lib/utils";

export type ActivityStepKind =
  | "thinking"
  | "planning"
  | "searching_files"
  | "reading_files"
  | "writing_files"
  | "editing_files"
  | "running_command"
  | "running_tests"
  | "installing_dependencies"
  | "building_project"
  | "git_operation"
  | "compacting_context"
  | "waiting_for_approval"
  | "completed"
  | "failed";

export interface ActivityStep {
  id: string;
  kind: ActivityStepKind;
  label: string;
  detail?: string;
  status: "running" | "done" | "error";
  filePath?: string;
}

function classifyTool(tool: DaemonToolCard): { kind: ActivityStepKind; label: string; filePath?: string } {
  const n = tool.name.toLowerCase();
  let parsed: Record<string, unknown> = {};
  try {
    const raw = JSON.parse(tool.input || "{}");
    if (raw && typeof raw === "object") parsed = raw as Record<string, unknown>;
  } catch {
  }
  const pathVal =
    typeof parsed.path === "string"
      ? parsed.path
      : typeof parsed.file_path === "string"
        ? parsed.file_path
        : typeof parsed.relative_path === "string"
          ? parsed.relative_path
          : undefined;
  const cmdVal = typeof parsed.command === "string" ? parsed.command : tool.input;
  const cmdLower = (cmdVal || "").toLowerCase();
  const shortPath = pathVal ? pathVal.replace(/\\/g, "/").split("/").slice(-2).join("/") : "";

  if (n.startsWith("desktop_")) {
    if (n === "desktop_screenshot") return { kind: "reading_files", label: "Captured desktop screenshot" };
    if (n === "desktop_open_application") return { kind: "running_command", label: `Opened ${typeof parsed.target === "string" ? parsed.target : "application"}` };
    if (n === "desktop_find_window") return { kind: "searching_files", label: typeof parsed.query === "string" ? `Found window "${parsed.query}"` : "Listed open windows" };
    if (n === "desktop_switch_window") return { kind: "running_command", label: `Switched window (${typeof parsed.title_contains === "string" ? parsed.title_contains : parsed.action || "focus"})` };
    if (n === "desktop_click") return { kind: "running_command", label: `Clicked (${parsed.x ?? "?"}, ${parsed.y ?? "?"})` };
    if (n === "desktop_type") return { kind: "editing_files", label: "Typed into active window" };
    if (n === "desktop_keypress") return { kind: "running_command", label: `Pressed ${Array.isArray(parsed.keys) ? parsed.keys.join("+") : "keys"}` };
    if (n === "desktop_scroll") return { kind: "running_command", label: `Scrolled (${parsed.dx ?? 0}, ${parsed.dy ?? 0})` };
    return { kind: "running_command", label: tool.name };
  }
  if (n.startsWith("filesystem_")) {
    const p = shortPath || (typeof parsed.source === "string" ? parsed.source.replace(/\\/g, "/").split("/").slice(-2).join("/") : "");
    if (n === "filesystem_list") return { kind: "searching_files", label: p ? `Listed ${p}` : "Listed drives" };
    if (n === "filesystem_search") return { kind: "searching_files", label: `Searched "${typeof parsed.query === "string" ? parsed.query : ""}"` };
    if (n === "filesystem_read") return { kind: "reading_files", label: p ? `Read ${p}` : "Read file", filePath: pathVal };
    if (n === "filesystem_write") return { kind: "writing_files", label: p ? `Created ${p}` : "Created file", filePath: pathVal };
    if (n === "filesystem_move") return { kind: "editing_files", label: p ? `Moved ${p}` : "Moved path" };
    if (n === "filesystem_copy") return { kind: "writing_files", label: p ? `Copied ${p}` : "Copied path" };
    if (n === "filesystem_mkdir") return { kind: "writing_files", label: p ? `Created folder ${p}` : "Created folder" };
    if (n === "filesystem_delete") return { kind: "editing_files", label: p ? `Deleted ${p}` : "Deleted path" };
    if (n === "filesystem_stat") return { kind: "reading_files", label: p ? `Inspected ${p}` : "Inspected path" };
  }
  if (n.startsWith("terminal_")) {
    if (n === "terminal_start_session") return { kind: "running_command", label: `Started ${typeof parsed.shell === "string" ? parsed.shell : "powershell"} session` };
    if (n === "terminal_send_input") return { kind: "running_command", label: `Ran: ${typeof parsed.input === "string" ? parsed.input.slice(0, 44) : "command"}` };
    if (n === "terminal_read_output") return { kind: "reading_files", label: "Read command output" };
    if (n === "terminal_stop_process") return { kind: "running_command", label: "Stopped process" };
    if (n === "terminal_execute") return { kind: "running_command", label: cmdVal ? `Ran: ${cmdVal.trim().slice(0, 52)}` : "Ran command" };
  }
  if (n.includes("compact")) {
    return { kind: "compacting_context", label: tool.status === "running" || tool.status === "starting" ? "Compacting context…" : "Compacted context" };
  }
  if (n.includes("read") || n.includes("view") || n.includes("cat")) {
    return { kind: "reading_files", label: shortPath ? `Read ${shortPath}` : `Read via ${tool.name}`, filePath: pathVal };
  }
  if (n.includes("search") || n.includes("grep") || n.includes("glob") || n.includes("find") || n.includes("list")) {
    return { kind: "searching_files", label: typeof parsed.query === "string" ? `Searched "${parsed.query}"` : `Searched files (${tool.name})` };
  }
  if (n.includes("write") || n.includes("create")) {
    return { kind: "writing_files", label: shortPath ? `Created ${shortPath}` : `Created file (${tool.name})`, filePath: pathVal };
  }
  if (n.includes("edit") || n.includes("patch") || n.includes("replace") || n.includes("modify")) {
    return { kind: "editing_files", label: shortPath ? `Edited ${shortPath}` : `Edited file (${tool.name})`, filePath: pathVal };
  }
  if (n.includes("git")) {
    return { kind: "git_operation", label: shortPath ? `Git ${shortPath}` : `Git operation (${tool.name})` };
  }
  if (n.includes("bash") || n.includes("shell") || n.includes("exec") || n.includes("command") || n.includes("run")) {
    if (/(test|pytest|vitest|jest|cargo test|npm test)/.test(cmdLower)) {
      return { kind: "running_tests", label: tool.status === "running" || tool.status === "starting" ? "Running tests…" : "Ran tests" };
    }
    if (/(npm install|pnpm install|yarn install|pip install|cargo add|cargo fetch)/.test(cmdLower)) {
      return { kind: "installing_dependencies", label: "Installed dependencies" };
    }
    if (/(build|tsc|vite build|cargo build|cargo check)/.test(cmdLower)) {
      return { kind: "building_project", label: tool.status === "running" || tool.status === "starting" ? "Building project…" : "Built project" };
    }
    if (cmdLower.trimStart().startsWith("git ")) {
      return { kind: "git_operation", label: cmdVal.trim().slice(0, 56) };
    }
    return { kind: "running_command", label: cmdVal ? `Ran: ${cmdVal.trim().slice(0, 52)}` : "Ran command" };
  }
  if (n.includes("plan") || n.includes("todo")) {
    return { kind: "planning", label: "Updated plan" };
  }
  return { kind: "running_command", label: tool.name };
}

function isErrorStatus(status: string): boolean {
  const s = status.toLowerCase();
  return s === "error" || s === "failed" || s === "cancelled" || s === "canceled" || s === "rejected";
}

function StepStatusIcon({ status }: { status: ActivityStep["status"] }) {
  if (status === "running") {
    return <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent)]" aria-label="Running" />;
  }
  if (status === "error") {
    return (
      <span
        aria-label="Failed"
        className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--error)]/12 text-[var(--error)]"
      >
        <X className="h-2.5 w-2.5" strokeWidth={2.5} />
      </span>
    );
  }
  return (
    <span
      aria-label="Completed"
      className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--success)]/12 text-[var(--success)]"
    >
      <Check className="h-2.5 w-2.5" strokeWidth={2.5} />
    </span>
  );
}

interface ExecutionActivityProps {
  reasoning?: string;
  reasoningDone?: boolean;
  tools?: DaemonToolCard[];
  isRunning?: boolean;
  elapsedLabel?: string;
  changedFilesCount?: number;
  compacting?: boolean;
  onOpenFile?: (relativePath: string) => void;
  onCancel?: () => void;
  defaultExpanded?: boolean;
}

export function ExecutionActivity({
  reasoning,
  reasoningDone,
  tools = [],
  isRunning = false,
  elapsedLabel,
  changedFilesCount = 0,
  compacting = false,
  onOpenFile,
  onCancel,
  defaultExpanded,
}: ExecutionActivityProps) {
  const [expanded, setExpanded] = useState(defaultExpanded ?? isRunning);
  const [openToolId, setOpenToolId] = useState<string | null>(null);

  const steps = useMemo<ActivityStep[]>(() => {
    const out: ActivityStep[] = [];
    if (compacting) {
      out.push({
        id: "compact-live",
        kind: "compacting_context",
        label: "Compacting context…",
        status: "running",
      });
    }
    if (reasoning && reasoning.trim()) {
      out.push({
        id: "reasoning",
        kind: "thinking",
        label: reasoningDone ? "Thought through the request" : "Thinking",
        detail: undefined,
        status: reasoningDone ? "done" : "running",
      });
    }
    for (const t of tools) {
      const info = classifyTool(t);
      const st: ActivityStep["status"] =
        t.status === "running" || t.status === "starting"
          ? "running"
          : isErrorStatus(t.status)
            ? "error"
            : "done";
      const detail = t.error || t.output || t.input || undefined;
      out.push({
        id: t.id,
        kind: info.kind,
        label: info.label,
        detail: detail ? detail.slice(0, 2000) : undefined,
        status: st,
        filePath: info.filePath,
      });
    }
    return out;
  }, [compacting, reasoning, reasoningDone, tools]);

  if (steps.length === 0 && !isRunning) return null;

  const completedCount = steps.filter((s) => s.status === "done").length;
  const failedCount = steps.filter((s) => s.status === "error").length;
  const activeStep = steps.find((s) => s.status === "running");

  const headerText = isRunning
    ? activeStep?.label || "Working on your request…"
    : failedCount > 0
      ? `${completedCount} completed · ${failedCount} failed`
      : [
          `${steps.length} step${steps.length === 1 ? "" : "s"} completed`,
          elapsedLabel ? `in ${elapsedLabel}` : null,
          changedFilesCount > 0 ? `${changedFilesCount} file${changedFilesCount === 1 ? "" : "s"} changed` : null,
        ]
          .filter(Boolean)
          .join(" · ");

  return (
    <div className="my-2.5 overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[0_1px_2px_rgba(17,17,17,0.04)]">
      <div className="flex items-center justify-between gap-2 px-3.5 py-2">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex min-w-0 flex-1 items-center gap-2 text-left text-[12px] text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)] cursor-pointer"
        >
          {expanded ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 shrink-0" />
          )}
          <StepStatusIcon status={isRunning ? "running" : failedCount > 0 ? "error" : "done"} />
          <span className={cn("truncate font-medium", isRunning && "text-[var(--text-primary)]")}>
            {headerText}
          </span>
        </button>

        {isRunning && onCancel && (
          <button
            type="button"
            onClick={onCancel}
            title="Stop running step"
            aria-label="Stop running step"
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] transition-colors hover:border-[var(--error)] hover:bg-[var(--error)]/10 hover:text-[var(--error)] cursor-pointer"
          >
            <X className="h-3 w-3" strokeWidth={2.2} />
          </button>
        )}
      </div>

      {expanded && steps.length > 0 && (
        <div className="space-y-1.5 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)]/55 p-2">
          {steps.map((s) => {
            const detailOpen = openToolId === s.id;
            return (
              <div
                key={s.id}
                className="overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
              >
                <div className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <StepStatusIcon status={s.status} />
                    {s.filePath && onOpenFile ? (
                      <button
                        type="button"
                        onClick={() => onOpenFile(s.filePath!)}
                        className="truncate text-left font-medium text-[var(--text-primary)] transition-colors hover:text-[var(--accent)] hover:underline cursor-pointer"
                      >
                        {s.label}
                      </button>
                    ) : (
                      <button
                        type="button"
                        onClick={() => s.detail && setOpenToolId(detailOpen ? null : s.id)}
                        className={cn(
                          "truncate text-left font-medium",
                          s.status === "error" ? "text-[var(--error)]" : "text-[var(--text-primary)]",
                          s.detail && "hover:text-[var(--accent)] cursor-pointer"
                        )}
                      >
                        {s.label}
                      </button>
                    )}
                  </div>

                  {s.detail && (
                    <button
                      type="button"
                      onClick={() => setOpenToolId(detailOpen ? null : s.id)}
                      className="shrink-0 rounded-full px-2 py-0.5 font-mono text-[10px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      {detailOpen ? "Hide" : "Details"}
                    </button>
                  )}
                </div>

                {detailOpen && s.detail && (
                  <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 font-mono text-[10.5px] leading-[1.55] text-[var(--text-primary)]">
                    {s.detail}
                  </pre>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
