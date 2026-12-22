import { useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  File,
  FileCode2,
  FileJson,
  FileText,
  MoreHorizontal,
} from "lucide-react";
import { FileActionMenu } from "../components/chat/FileActionMenu";
import type { GitChangedFile, GitDiffSnapshot } from "../lib/types";
import { cn } from "../lib/utils";

interface FileChangesSummaryProps {
  snapshot: GitDiffSnapshot | null;
  projectId?: string | null;
  heading?: string;
  scopeBadge?: string | null;
  onOpenDiff: (relativePath: string) => void;
  onOpenFile: (relativePath: string) => void;
  onRevertFile: (relativePath: string) => Promise<void>;
  onNotify?: (tone: "success" | "error" | "info", title: string, description?: string) => void;
}

function statusMeta(f: GitChangedFile): { code: string; label: string; cls: string; deleted: boolean } {
  const raw = `${f.index_status}${f.worktree_status}`.trim();
  if (raw.includes("?")) return { code: "U", label: "Created", cls: "text-[var(--success)]", deleted: false };
  if (raw.includes("D")) return { code: "D", label: "Deleted", cls: "text-[var(--error)]", deleted: true };
  if (raw.includes("A")) return { code: "A", label: "Created", cls: "text-[var(--success)]", deleted: false };
  return { code: "M", label: "Modified", cls: "text-[var(--warning)]", deleted: false };
}

function fileTypeIcon(name: string) {
  const ext = name.includes(".") ? name.split(".").pop()?.toLowerCase() || "" : "";
  if (["json", "toml", "yaml", "yml"].includes(ext)) {
    return <FileJson className="h-3.5 w-3.5 shrink-0 text-[var(--warning)]" />;
  }
  if (["md", "txt", "log"].includes(ext)) {
    return <FileText className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />;
  }
  if (["ts", "tsx", "js", "jsx", "rs", "py", "html", "css", "scss", "go", "sql", "ps1", "sh"].includes(ext)) {
    return <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />;
  }
  return <File className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />;
}

function perFileStats(diff: string): Map<string, { add: number; del: number }> {
  const map = new Map<string, { add: number; del: number }>();
  let current: string | null = null;
  for (const line of (diff || "").split("\n")) {
    if (line.startsWith("diff --git ")) {
      const parts = line.split(" b/");
      current = parts.length > 1 ? parts[1].trim() : null;
      if (current && !map.has(current)) map.set(current, { add: 0, del: 0 });
    } else if (current) {
      if (line.startsWith("+") && !line.startsWith("+++")) {
        map.get(current)!.add += 1;
      } else if (line.startsWith("-") && !line.startsWith("---")) {
        map.get(current)!.del += 1;
      }
    }
  }
  return map;
}

export function FileChangesSummary({
  snapshot,
  projectId = null,
  heading = "Conversation changes",
  scopeBadge = null,
  onOpenDiff,
  onOpenFile,
  onRevertFile,
  onNotify,
}: FileChangesSummaryProps) {
  const [open, setOpen] = useState(true);
  const [menu, setMenu] = useState<{
    path: string;
    deleted: boolean;
    point: { x: number; y: number };
  } | null>(null);

  const files = snapshot?.files ?? [];
  if (files.length === 0) return null;

  const stats = perFileStats(snapshot?.diff || "");

  return (
    <div className="my-3 overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[0_1px_2px_rgba(17,17,17,0.03)]">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer"
      >
        <div className="flex items-center gap-2">
          {open ? (
            <ChevronDown className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
          )}
          <span className="font-mono text-[10.5px] font-semibold uppercase tracking-[0.08em] text-[var(--text-primary)]">
            {heading}
          </span>
          <span className="font-mono text-[10.5px] text-[var(--text-secondary)]">
            · {files.length}
          </span>
        </div>
        <div className="flex items-center gap-2">
          {scopeBadge && (
            <span className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-secondary)]">
              {scopeBadge}
            </span>
          )}
          {snapshot?.branch && (
            <span className="font-mono text-[10px] text-[var(--text-secondary)]">
              {snapshot.branch}
            </span>
          )}
        </div>
      </button>

      {open && (
        <div className="divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)]">
          {files.slice(0, 12).map((f) => {
            const st = statusMeta(f);
            const norm = f.path.replace(/\\/g, "/");
            const fileName = norm.split("/").pop() || norm;
            const count = stats.get(norm);
            const isMenuActive = menu?.path === norm;

            return (
              <div
                key={norm}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setMenu({ path: norm, deleted: st.deleted, point: { x: e.clientX, y: e.clientY } });
                }}
                className="group relative flex items-center justify-between gap-2 px-3 py-1.5 text-[12px] hover:bg-[var(--bg-hover)]"
              >
                <button
                  type="button"
                  onClick={() => (st.deleted ? onOpenDiff(norm) : onOpenFile(norm))}
                  title={st.deleted ? `Deleted · View diff for ${norm}` : `Open ${norm} (right-click for more actions)`}
                  className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
                >
                  {fileTypeIcon(fileName)}
                  <span className="truncate font-mono text-[11.5px] font-medium text-[var(--text-primary)]">
                    {fileName}
                  </span>
                  {norm !== fileName && (
                    <span className="hidden truncate font-mono text-[10.5px] text-[var(--text-secondary)] sm:inline">
                      {norm}
                    </span>
                  )}
                </button>

                <div className="flex shrink-0 items-center gap-2">
                  {count && (count.add > 0 || count.del > 0) && (
                    <span className="font-mono text-[10.5px]">
                      <span className="text-[var(--success)]">+{count.add}</span>{" "}
                      <span className="text-[var(--error)]">-{count.del}</span>
                    </span>
                  )}
                  <span className={cn("font-mono text-[10px] font-medium", st.cls)}>
                    {st.label}
                  </span>
                  <button
                    type="button"
                    aria-label={`File actions for ${fileName}`}
                    title="File actions"
                    onClick={(e) => {
                      const rect = e.currentTarget.getBoundingClientRect();
                      setMenu(
                        isMenuActive
                          ? null
                          : { path: norm, deleted: st.deleted, point: { x: rect.right - 208, y: rect.bottom + 4 } }
                      );
                    }}
                    className={cn(
                      "rounded-[var(--radius-xs)] p-1 text-[var(--text-secondary)] transition-opacity hover:bg-[var(--bg-active)] hover:text-[var(--text-primary)] cursor-pointer",
                      isMenuActive ? "opacity-100" : "opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                    )}
                  >
                    <MoreHorizontal className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            );
          })}
          {files.length > 12 && (
            <button
              type="button"
              onClick={() => onOpenDiff("")}
              className="w-full px-3 py-1.5 text-left font-mono text-[11px] text-[var(--accent)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              View all {files.length} changed files →
            </button>
          )}
        </div>
      )}

      <FileActionMenu
        open={Boolean(menu)}
        anchorPoint={menu?.point ?? null}
        filePath={menu?.path ?? ""}
        projectId={projectId}
        deleted={menu?.deleted ?? false}
        onClose={() => setMenu(null)}
        onOpenFile={onOpenFile}
        onOpenDiff={onOpenDiff}
        onRevertFile={onRevertFile}
        onNotify={onNotify}
      />
    </div>
  );
}
