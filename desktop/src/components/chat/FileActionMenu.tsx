import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  Check,
  Copy,
  FileCode2,
  FolderOpen,
  GitCompare,
  RotateCcw,
  Search,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";

export interface FileActionMenuProps {
  open: boolean;
  anchorPoint: { x: number; y: number } | null;
  filePath: string;
  projectId?: string | null;
  deleted?: boolean;
  onClose: () => void;
  onOpenFile?: (path: string) => void;
  onOpenDiff?: (path: string) => void;
  onRevertFile?: (path: string) => Promise<void> | void;
  onNotify?: (tone: "success" | "error" | "info", title: string, description?: string) => void;
}

export function extractFileName(rawPath: string): string {
  const cleaned = rawPath.replace(/^file:\/\/\/?/i, "").replace(/\\/g, "/");
  const seg = cleaned.split("/").pop() || cleaned;
  try {
    return decodeURIComponent(seg);
  } catch {
    return seg;
  }
}

/**
 * Shared compact Swiss Editorial file-action context menu.
 * Triggered by right-click or `···` across Files Changed, assistant message file links,
 * and chat file references. Viewport-clamped, Escape/outside-dismiss, keyboard navigable.
 */
export function FileActionMenu({
  open,
  anchorPoint,
  filePath,
  projectId = null,
  deleted = false,
  onClose,
  onOpenFile,
  onOpenDiff,
  onRevertFile,
  onNotify,
}: FileActionMenuProps) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const [copied, setCopied] = useState(false);

  useLayoutEffect(() => {
    if (!open || !anchorPoint) return;
    const vw = typeof window !== "undefined" ? window.innerWidth : 1280;
    const vh = typeof window !== "undefined" ? window.innerHeight : 720;
    const mw = menuRef.current?.offsetWidth || 208;
    const mh = menuRef.current?.offsetHeight || 196;
    const left = Math.max(8, Math.min(anchorPoint.x, vw - mw - 8));
    const top = Math.max(8, Math.min(anchorPoint.y, vh - mh - 8));
    setPos({ left, top });
  }, [open, anchorPoint]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
        return;
      }
      if (!menuRef.current) return;
      const items = Array.from(
        menuRef.current.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]:not(:disabled)')
      );
      if (items.length === 0) return;
      const idx = items.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === "ArrowDown") {
        e.preventDefault();
        items[(idx + 1) % items.length].focus();
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        items[(idx - 1 + items.length) % items.length].focus();
      }
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    window.setTimeout(() => {
      menuRef.current
        ?.querySelector<HTMLButtonElement>('button[role="menuitem"]:not(:disabled)')
        ?.focus();
    }, 0);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open, onClose]);

  if (!open || !anchorPoint || typeof document === "undefined") return null;

  const isFileUriOrAbs = /^file:\/\//i.test(filePath) || /^[A-Za-z]:[\\/]/.test(filePath) || filePath.startsWith("/");

  const handleOpenFile = async () => {
    onClose();
    if (isFileUriOrAbs && isTauriRuntime()) {
      try {
        await alphaIpc.openFileInOs(projectId, filePath);
      } catch (err) {
        onNotify?.("error", "Could not open file", String(err));
      }
      return;
    }
    if (onOpenFile) {
      onOpenFile(filePath);
    } else if (isTauriRuntime()) {
      try {
        await alphaIpc.openFileInOs(projectId, filePath);
      } catch (err) {
        onNotify?.("error", "Could not open file", String(err));
      }
    }
  };

  const handleCopyPath = async () => {
    onClose();
    try {
      const abs = isTauriRuntime()
        ? await alphaIpc.resolveWorkspaceAbsPath(projectId, filePath)
        : filePath;
      await navigator.clipboard.writeText(abs);
      setCopied(true);
      onNotify?.("success", "Path copied", abs);
      window.setTimeout(() => setCopied(false), 1200);
    } catch (err) {
      onNotify?.("error", "Could not copy path", String(err));
    }
  };

  const handleOpenExplorer = async () => {
    onClose();
    if (!isTauriRuntime()) {
      onNotify?.("info", "Explorer requires the desktop app.");
      return;
    }
    try {
      await alphaIpc.revealFileInExplorer(projectId, filePath);
    } catch (err) {
      onNotify?.("error", "Could not open Explorer", String(err));
    }
  };

  const handleSearchInFiles = () => {
    onClose();
    const name = extractFileName(filePath);
    window.dispatchEvent(new CustomEvent("alpha-search-in-files", { detail: name }));
  };

  const itemCls =
    "flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[11.5px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] focus-visible:bg-[var(--bg-hover)] focus-visible:outline-none cursor-pointer disabled:opacity-40";

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      aria-label={`Actions for ${extractFileName(filePath)}`}
      style={{ position: "fixed", left: pos.left, top: pos.top, zIndex: 120 }}
      className="w-52 border border-[var(--border-strong)] bg-[#F5F5F3] p-1 text-[#111111] shadow-[0_12px_32px_rgba(17,17,17,0.16)]"
    >
      {!deleted && (
        <button type="button" role="menuitem" onClick={() => void handleOpenFile()} className={itemCls}>
          <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />
          <span>Open File</span>
        </button>
      )}
      <button type="button" role="menuitem" onClick={() => void handleCopyPath()} className={itemCls}>
        {copied ? (
          <Check className="h-3.5 w-3.5 shrink-0 text-[var(--success)]" aria-hidden="true" />
        ) : (
          <Copy className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
        )}
        <span>Copy as Path</span>
      </button>
      {!deleted && (
        <button type="button" role="menuitem" onClick={() => void handleOpenExplorer()} className={itemCls}>
          <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
          <span>Open in Explorer</span>
        </button>
      )}
      <button type="button" role="menuitem" onClick={handleSearchInFiles} className={itemCls}>
        <Search className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
        <span>Search in Files</span>
      </button>

      {(onOpenDiff || onRevertFile) && (
        <div className="my-1 border-t border-[var(--border-subtle)]" />
      )}
      {onOpenDiff && (
        <button
          type="button"
          role="menuitem"
          onClick={() => {
            onClose();
            onOpenDiff(filePath);
          }}
          className={itemCls}
        >
          <GitCompare className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
          <span>{deleted ? "View Deleted Diff" : "View Diff"}</span>
        </button>
      )}
      {onRevertFile && (
        <button
          type="button"
          role="menuitem"
          onClick={() => {
            onClose();
            void onRevertFile(filePath);
          }}
          className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[11.5px] text-[var(--error)] hover:bg-[var(--bg-hover)] focus-visible:bg-[var(--bg-hover)] focus-visible:outline-none cursor-pointer"
        >
          <RotateCcw className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span>Revert File</span>
        </button>
      )}
    </div>,
    document.body
  );
}
