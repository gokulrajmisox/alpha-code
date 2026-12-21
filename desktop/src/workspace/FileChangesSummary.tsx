import { useState } from "react";
import { ChevronDown, ChevronRight, FileCode2, RotateCcw } from "lucide-react";
import type { GitChangedFile, GitDiffSnapshot } from "../lib/types";
import { cn } from "../lib/utils";

interface FileChangesSummaryProps {
  snapshot: GitDiffSnapshot | null;
  onOpenDiff: (relativePath: string) => void;
  onOpenFile: (relativePath: string) => void;
  onRevertFile: (relativePath: string) => Promise<void>;
}

function statusLetter(f: GitChangedFile): { code: string; cls: string } {
  const raw = `${f.index_status}${f.worktree_status}`.trim();
  if (raw.includes("?")) return { code: "U", cls: "text-[var(--success)]" };
  if (raw.includes("D")) return { code: "D", cls: "text-[var(--error)]" };
  if (raw.includes("A")) return { code: "A", cls: "text-[var(--success)]" };
  return { code: "M", cls: "text-[var(--warning)]" };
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
  onOpenDiff,
  onOpenFile,
  onRevertFile,
}: FileChangesSummaryProps) {
  const [open, setOpen] = useState(true);
  const [reverting, setReverting] = useState<string | null>(null);

  const files = snapshot?.files ?? [];
  if (files.length === 0) return null;

  const stats = perFileStats(snapshot?.diff || "");

  const handleRevert = async (path: string) => {
    setReverting(path);
    try {
      await onRevertFile(path);
    } finally {
      setReverting(null);
    }
  };

  return (
    <div className="my-3 border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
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
            Changes
          </span>
          <span className="font-mono text-[10.5px] text-[var(--text-secondary)]">
            {files.length} file{files.length === 1 ? "" : "s"}
          </span>
        </div>
        {snapshot?.branch && (
          <span className="font-mono text-[10px] text-[var(--text-secondary)]">
            {snapshot.branch}
          </span>
        )}
      </button>

      {open && (
        <div className="divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)]">
          {files.slice(0, 12).map((f) => {
            const st = statusLetter(f);
            const norm = f.path.replace(/\\/g, "/");
            const count = stats.get(norm);
            return (
              <div
                key={norm}
                className="group flex items-center justify-between gap-2 px-3 py-1.5 text-[12px] hover:bg-[var(--bg-hover)]"
              >
                <button
                  type="button"
                  onClick={() => onOpenDiff(norm)}
                  className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
                >
                  <span className={cn("w-3 font-mono text-[11px] font-semibold", st.cls)}>
                    {st.code}
                  </span>
                  <span className="truncate font-mono text-[11.5px] text-[var(--text-primary)]">
                    {norm}
                  </span>
                </button>

                <div className="flex shrink-0 items-center gap-2">
                  {count && (count.add > 0 || count.del > 0) && (
                    <span className="font-mono text-[10.5px]">
                      <span className="text-[var(--success)]">+{count.add}</span>{" "}
                      <span className="text-[var(--error)]">-{count.del}</span>
                    </span>
                  )}
                  <button
                    type="button"
                    onClick={() => onOpenFile(norm)}
                    title="Open in editor"
                    className="p-1 text-[var(--text-secondary)] opacity-0 transition-opacity hover:text-[var(--text-primary)] group-hover:opacity-100 cursor-pointer"
                  >
                    <FileCode2 className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    disabled={reverting === norm}
                    onClick={() => void handleRevert(norm)}
                    title="Revert file"
                    className="p-1 text-[var(--text-secondary)] opacity-0 transition-opacity hover:text-[var(--error)] group-hover:opacity-100 cursor-pointer disabled:opacity-40"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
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
    </div>
  );
}
