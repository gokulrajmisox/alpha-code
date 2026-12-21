import { useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronRight,
  CircleDashed,
  Loader2,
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
    // plain text input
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
    if (n === "desktop_find_window") return { kind: "searching_files", label: typeof parsed.query === "string" ? `Found window matching "${parsed.query}"` : "Listed open windows" };
    if (n === "desktop_switch_window") return { kind: "running_command", label: `Switched window (${typeof parsed.title_contains === "string" ? parsed.title_contains : parsed.action || "focus"})` };
    if (n === "desktop_click") return { kind: "running_command", label: `Clicked desktop (${parsed.x ?? "?"}, ${parsed.y ?? "?"})` };
    if (n === "desktop_type") return { kind: "editing_files", label: "Typed text into active window" };
    if (n === "desktop_keypress") return { kind: "running_command", label: `Pressed ${Array.isArray(parsed.keys) ? parsed.keys.join("+") : "keys"}` };
    if (n === "desktop_scroll") return { kind: "running_command", label: `Scrolled desktop (${parsed.dx ?? 0}, ${parsed.dy ?? 0})` };
    return { kind: "running_command", label: tool.name };
  }
  if (n.startsWith("filesystem_")) {
    const p = shortPath || (typeof parsed.source === "string" ? parsed.source.replace(/\\/g, "/").split("/").slice(-2).join("/") : "");
    if (n === "filesystem_list") return { kind: "searching_files", label: p ? `Listed ${p}` : "Listed drives" };
    if (n === "filesystem_search") return { kind: "searching_files", label: `Searched "${typeof parsed.query === "string" ? parsed.query : ""}"` };
    if (n === "filesystem_read") return { kind: "reading_files", label: p ? `Read ${p}` : "Read file", filePath: pathVal };
    if (n === "filesystem_write") return { kind: "writing_files", label: p ? `Wrote ${p}` : "Wrote file", filePath: pathVal };
    if (n === "filesystem_move") return { kind: "editing_files", label: p ? `Moved ${p}` : "Moved path" };
    if (n === "filesystem_copy") return { kind: "writing_files", label: p ? `Copied ${p}` : "Copied path" };
    if (n === "filesystem_mkdir") return { kind: "writing_files", label: p ? `Created folder ${p}` : "Created folder" };
    if (n === "filesystem_delete") return { kind: "editing_files", label: p ? `Deleted ${p}` : "Deleted path" };
    if (n === "filesystem_stat") return { kind: "reading_files", label: p ? `Inspected ${p}` : "Inspected path" };
  }
  if (n.startsWith("terminal_")) {
    if (n === "terminal_start_session") return { kind: "running_command", label: `Started ${typeof parsed.shell === "string" ? parsed.shell : "powershell"} session` };
    if (n === "terminal_send_input") return { kind: "running_command", label: `Sent input: ${typeof parsed.input === "string" ? parsed.input.slice(0, 44) : "command"}` };
    if (n === "terminal_read_output") return { kind: "reading_files", label: "Read terminal output" };
    if (n === "terminal_stop_process") return { kind: "running_command", label: "Stopped terminal process" };
    if (n === "terminal_execute") return { kind: "running_command", label: cmdVal ? `Ran: ${cmdVal.trim().slice(0, 52)}` : "Ran terminal command" };
  }
  if (n.includes("compact")) {
    return { kind: "compacting_context", label: tool.status === "running" || tool.status === "starting" ? "Compacting conversation context…" : "Context compacted · Continuing task" };
  }
  if (n.includes("read") || n.includes("view") || n.includes("cat")) {
    return { kind: "reading_files", label: shortPath ? `Read ${shortPath}` : `Read via ${tool.name}`, filePath: pathVal };
  }
  if (n.includes("search") || n.includes("grep") || n.includes("glob") || n.includes("find") || n.includes("list")) {
    return { kind: "searching_files", label: typeof parsed.query === "string" ? `Searched "${parsed.query}"` : `Searched workspace (${tool.name})` };
  }
  if (n.includes("write") || n.includes("create")) {
    return { kind: "writing_files", label: shortPath ? `Wrote ${shortPath}` : `Wrote file (${tool.name})`, filePath: pathVal };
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
    return { kind: "running_command", label: cmdVal ? `Ran: ${cmdVal.trim().slice(0, 52)}` : `Ran ${tool.name}` };
  }
  if (n.includes("plan") || n.includes("todo")) {
    return { kind: "planning", label: "Updated plan" };
  }
  return { kind: "running_command", label: tool.name };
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
        label: "Compacting conversation context…",
        status: "running",
      });
    }
    if (reasoning && reasoning.trim()) {
      out.push({
        id: "reasoning",
        kind: "thinking",
        label: reasoningDone ? "Thought through the request" : "Thinking…",
        detail: reasoning.trim().slice(0, 600),
        status: reasoningDone ? "done" : "running",
      });
    }
    for (const t of tools) {
      const info = classifyTool(t);
      const st: ActivityStep["status"] =
        t.status === "running" || t.status === "starting"
          ? "running"
          : t.status === "error"
            ? "error"
            : "done";
      out.push({
        id: t.id,
        kind: info.kind,
        label: info.label,
        detail: t.error || t.output || t.input || undefined,
        status: st,
        filePath: info.filePath,
      });
    }
    return out;
  }, [compacting, reasoning, reasoningDone, tools]);

  if (steps.length === 0 && !isRunning) return null;

  const hasError = steps.some((s) => s.status === "error");
  const activeStep = steps.find((s) => s.status === "running");

  const headerText = isRunning
    ? activeStep?.label || "Working on your request…"
    : hasError
      ? `Finished with errors · ${steps.length} step${steps.length === 1 ? "" : "s"}`
      : [
          elapsedLabel ? `Completed in ${elapsedLabel}` : `Completed · ${steps.length} step${steps.length === 1 ? "" : "s"}`,
          changedFilesCount > 0 ? `${changedFilesCount} file${changedFilesCount === 1 ? "" : "s"} changed` : null,
        ]
          .filter(Boolean)
          .join(" · ");

  return (
    <div className="my-2 border-l-2 border-[var(--border-strong)] pl-3">
      <button
        type="button"
        onClick={() => setExpanded((v) => !v)}
        className="flex w-full items-center gap-2 py-1 text-left text-[12px] text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)] cursor-pointer"
      >
        {expanded ? (
          <ChevronDown className="h-3.5 w-3.5 shrink-0" />
        ) : (
          <ChevronRight className="h-3.5 w-3.5 shrink-0" />
        )}
        {isRunning ? (
          <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent)]" />
        ) : hasError ? (
          <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[var(--error)]" />
        ) : (
          <Check className="h-3.5 w-3.5 shrink-0 text-[var(--success)]" />
        )}
        <span className={cn("truncate font-medium", isRunning && "text-[var(--text-primary)]")}>
          {headerText}
        </span>
      </button>

      {expanded && steps.length > 0 && (
        <div className="mt-1 space-y-1 pb-1 pl-5">
          {steps.map((s) => {
            const detailOpen = openToolId === s.id;
            return (
              <div key={s.id} className="text-[12px]">
                <div className="flex items-center gap-2 py-0.5">
                  {s.kind === "compacting_context" ? (
                    <CircleDashed className={cn("h-3 w-3 shrink-0", s.status === "running" && "animate-spin text-[var(--accent)]")} />
                  ) : s.status === "running" ? (
                    <Loader2 className="h-3 w-3 shrink-0 animate-spin text-[var(--accent)]" />
                  ) : s.status === "error" ? (
                    <AlertTriangle className="h-3 w-3 shrink-0 text-[var(--error)]" />
                  ) : (
                    <Check className="h-3 w-3 shrink-0 text-[var(--success)]" />
                  )}

                  {s.filePath && onOpenFile ? (
                    <button
                      type="button"
                      onClick={() => onOpenFile(s.filePath!)}
                      className="truncate text-left text-[var(--text-primary)] hover:text-[var(--accent)] hover:underline cursor-pointer"
                    >
                      {s.label}
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={() => s.detail && setOpenToolId(detailOpen ? null : s.id)}
                      className={cn(
                        "truncate text-left",
                        s.status === "error" ? "text-[var(--error)]" : "text-[var(--text-secondary)]",
                        s.detail && "hover:text-[var(--text-primary)] cursor-pointer"
                      )}
                    >
                      {s.label}
                    </button>
                  )}
                </div>

                {detailOpen && s.detail && (
                  <pre className="mt-1 max-h-40 overflow-auto border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 font-mono text-[10.5px] leading-[1.5] text-[var(--text-primary)] whitespace-pre-wrap">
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
