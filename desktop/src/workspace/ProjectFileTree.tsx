import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  File,
  FileCode2,
  FileJson,
  FileText,
  Folder,
  FolderOpen,
  Image as ImageIcon,
  Loader2,
  RefreshCw,
  Search,
  Settings,
  X,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type { FileEntry, GitChangedFile, WorkspaceSearchHit } from "../lib/types";
import { cn } from "../lib/utils";

interface ProjectFileTreeProps {
  projectId: string | null;
  projectName: string | null;
  activeFile: string | null;
  onSelectFile: (relativePath: string) => void;
}

function fileIcon(name: string) {
  const lower = name.toLowerCase();
  const ext = lower.includes(".") ? lower.split(".").pop() || "" : "";
  if (["ts", "tsx", "js", "jsx", "mjs", "cjs", "rs", "py", "go", "java", "c", "cpp", "h", "css", "scss", "html", "sql", "sh", "ps1"].includes(ext)) {
    return <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />;
  }
  if (["json", "toml", "yaml", "yml"].includes(ext)) {
    return <FileJson className="h-3.5 w-3.5 shrink-0 text-[var(--warning)]" />;
  }
  if (["png", "jpg", "jpeg", "gif", "svg", "webp", "ico"].includes(ext)) {
    return <ImageIcon className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />;
  }
  if (["md", "txt", "license"].includes(ext) || lower.startsWith("readme")) {
    return <FileText className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />;
  }
  if (lower.startsWith(".") || lower.includes("config")) {
    return <Settings className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />;
  }
  return <File className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />;
}

function gitBadge(file: GitChangedFile | undefined): { label: string; cls: string } | null {
  if (!file) return null;
  const code = `${file.index_status}${file.worktree_status}`.trim();
  if (code.includes("?")) return { label: "U", cls: "text-[var(--success)]" };
  if (code.includes("D")) return { label: "D", cls: "text-[var(--error)]" };
  if (code.includes("A")) return { label: "A", cls: "text-[var(--success)]" };
  if (code.includes("M") || code.includes("R")) return { label: "M", cls: "text-[var(--warning)]" };
  return null;
}

function sortEntries(entries: FileEntry[]): FileEntry[] {
  return [...entries].sort((a, b) => {
    if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
}

function normalizeRel(path: string): string {
  return path.replace(/\\/g, "/").replace(/^\.\//, "").replace(/^\/+/, "");
}

export function ProjectFileTree({
  projectId,
  projectName,
  activeFile,
  onSelectFile,
}: ProjectFileTreeProps) {
  const [childrenMap, setChildrenMap] = useState<Record<string, FileEntry[]>>({});
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [loadingDirs, setLoadingDirs] = useState<Set<string>>(new Set());
  const [gitMap, setGitMap] = useState<Map<string, GitChangedFile>>(new Map());
  const [search, setSearch] = useState("");
  const [searchHits, setSearchHits] = useState<WorkspaceSearchHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [rootError, setRootError] = useState<string | null>(null);

  const loadDir = useCallback(
    async (relDir: string) => {
      if (!projectId || !isTauriRuntime()) return;
      const key = normalizeRel(relDir);
      setLoadingDirs((prev) => new Set(prev).add(key));
      try {
        const list = await alphaIpc.listWorkspaceDir(projectId, key);
        const filtered = list.filter(
          (e) =>
            e.name !== ".git" &&
            e.name !== "node_modules" &&
            e.name !== "target" &&
            e.name !== "dist" &&
            e.name !== "__pycache__"
        );
        setChildrenMap((prev) => ({ ...prev, [key]: sortEntries(filtered) }));
        if (key === "") setRootError(null);
      } catch (err) {
        if (key === "") setRootError(String(err));
      } finally {
        setLoadingDirs((prev) => {
          const next = new Set(prev);
          next.delete(key);
          return next;
        });
      }
    },
    [projectId]
  );

  const loadGitStatus = useCallback(async () => {
    if (!projectId || !isTauriRuntime()) {
      setGitMap(new Map());
      return;
    }
    try {
      const snap = await alphaIpc.getWorkspaceGitDiff(projectId, null, false);
      const map = new Map<string, GitChangedFile>();
      for (const f of snap.files || []) {
        map.set(normalizeRel(f.path), f);
      }
      setGitMap(map);
    } catch {
      setGitMap(new Map());
    }
  }, [projectId]);

  const refreshAll = useCallback(async () => {
    if (!projectId || !isTauriRuntime()) {
      setChildrenMap({});
      setGitMap(new Map());
      return;
    }
    await Promise.all([loadDir(""), loadGitStatus()]);
  }, [projectId, loadDir, loadGitStatus]);

  useEffect(() => {
    setChildrenMap({});
    setExpanded(new Set());
    setSearch("");
    setSearchHits([]);
    setRootError(null);
    if (projectId && isTauriRuntime()) {
      void refreshAll();
    }
  }, [projectId, refreshAll]);

  // Listen for "Search in Files" requests triggered from chat file rows or menus.
  useEffect(() => {
    const onSearchReq = (e: Event) => {
      const q = (e as CustomEvent<string>).detail;
      if (typeof q === "string" && q.trim()) {
        setSearch(q.trim());
      }
    };
    window.addEventListener("alpha-search-in-files", onSearchReq);
    window.addEventListener("alpha-search-in-files-mount", onSearchReq);
    return () => {
      window.removeEventListener("alpha-search-in-files", onSearchReq);
      window.removeEventListener("alpha-search-in-files-mount", onSearchReq);
    };
  }, []);

  useEffect(() => {
    const q = search.trim();
    if (!q || !projectId || !isTauriRuntime()) {
      setSearchHits([]);
      setSearching(false);
      return;
    }
    let alive = true;
    const timer = window.setTimeout(() => {
      setSearching(true);
      void alphaIpc
        .searchWorkspaceFiles(projectId, q, 60)
        .then((hits) => {
          if (alive) setSearchHits(hits);
        })
        .catch(() => {
          if (alive) setSearchHits([]);
        })
        .finally(() => {
          if (alive) setSearching(false);
        });
    }, 220);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [search, projectId]);

  const dirHasGitChange = useCallback(
    (dirRel: string): boolean => {
      const prefix = `${normalizeRel(dirRel)}/`;
      for (const key of gitMap.keys()) {
        if (key.startsWith(prefix)) return true;
      }
      return false;
    },
    [gitMap]
  );

  const toggleDir = useCallback(
    (dirRel: string) => {
      const key = normalizeRel(dirRel);
      setExpanded((prev) => {
        const next = new Set(prev);
        if (next.has(key)) {
          next.delete(key);
        } else {
          next.add(key);
          if (!childrenMap[key]) {
            void loadDir(key);
          }
        }
        return next;
      });
    },
    [childrenMap, loadDir]
  );

  const collapseAll = () => setExpanded(new Set());

  const expandTopDirs = () => {
    const rootEntries = childrenMap[""] || [];
    const next = new Set(expanded);
    for (const e of rootEntries) {
      if (e.is_dir) {
        const k = normalizeRel(e.path);
        next.add(k);
        if (!childrenMap[k]) void loadDir(k);
      }
    }
    setExpanded(next);
  };

  const uniqueSearchFiles = useMemo(() => {
    const seen = new Set<string>();
    const out: { path: string; line: number; preview: string }[] = [];
    for (const h of searchHits) {
      const p = normalizeRel(h.path);
      if (seen.has(p)) continue;
      seen.add(p);
      out.push({ path: p, line: h.line_number, preview: h.line_text });
    }
    return out;
  }, [searchHits]);

  const renderNodes = (parentRel: string, depth: number): React.ReactNode => {
    const list = childrenMap[parentRel];
    if (!list) {
      if (loadingDirs.has(parentRel)) {
        return (
          <div
            style={{ paddingLeft: `${depth * 12 + 12}px` }}
            className="flex items-center gap-1.5 py-1 text-[11px] text-[var(--text-secondary)]"
          >
            <Loader2 className="h-3 w-3 animate-spin" />
            <span>Loading…</span>
          </div>
        );
      }
      return null;
    }
    if (list.length === 0 && depth > 0) {
      return (
        <div
          style={{ paddingLeft: `${depth * 12 + 16}px` }}
          className="py-0.5 text-[11px] italic text-[var(--text-tertiary)]"
        >
          Empty
        </div>
      );
    }

    return list.map((entry) => {
      const rel = normalizeRel(entry.path);
      if (entry.is_dir) {
        const isOpen = expanded.has(rel);
        const dirty = dirHasGitChange(rel);
        return (
          <div key={rel}>
            <button
              type="button"
              onClick={() => toggleDir(rel)}
              style={{ paddingLeft: `${depth * 12 + 8}px` }}
              className="flex w-full items-center gap-1.5 pr-2 py-1 text-left text-[12px] text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              {isOpen ? (
                <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" />
              ) : (
                <ChevronRight className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" />
              )}
              {isOpen ? (
                <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
              ) : (
                <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
              )}
              <span className="truncate font-medium">{entry.name}</span>
              {dirty && <span className="ml-auto h-1.5 w-1.5 shrink-0 bg-[var(--warning)]" title="Contains modified files" />}
            </button>
            {isOpen && renderNodes(rel, depth + 1)}
          </div>
        );
      }

      const isActive = activeFile ? normalizeRel(activeFile) === rel : false;
      const badge = gitBadge(gitMap.get(rel));
      return (
        <button
          key={rel}
          type="button"
          onClick={() => onSelectFile(rel)}
          style={{ paddingLeft: `${depth * 12 + 22}px` }}
          className={cn(
            "flex w-full items-center gap-1.5 pr-2 py-1 text-left text-[12px] transition-colors cursor-pointer",
            isActive
              ? "bg-[var(--accent-soft)] text-[var(--accent)] font-medium border-l-2 border-[var(--accent)]"
              : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          )}
        >
          {fileIcon(entry.name)}
          <span className="truncate">{entry.name}</span>
          {badge && (
            <span className={cn("ml-auto font-mono text-[10px] font-semibold", badge.cls)}>
              {badge.label}
            </span>
          )}
        </button>
      );
    });
  };

  if (!projectId) {
    return (
      <div className="px-3 py-4 text-[11.5px] text-[var(--text-secondary)]">
        Select or add a project to browse files.
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Header */}
      <div className="flex items-center justify-between gap-1 px-3 py-1.5">
        <span className="truncate font-mono text-[10px] font-semibold uppercase tracking-[0.08em] text-[var(--text-secondary)]">
          {projectName || "Project"}
        </span>
        <div className="flex items-center gap-0.5">
          <button
            type="button"
            onClick={expandTopDirs}
            title="Expand folders"
            className="p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <ChevronsUpDown className="h-3 w-3" />
          </button>
          <button
            type="button"
            onClick={collapseAll}
            title="Collapse all"
            className="p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <ChevronsDownUp className="h-3 w-3" />
          </button>
          <button
            type="button"
            onClick={() => void refreshAll()}
            title="Refresh files & Git status"
            className="p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <RefreshCw className="h-3 w-3" />
          </button>
        </div>
      </div>

      {/* File Search */}
      <div className="px-2.5 pb-1.5">
        <div className="swiss-input flex h-7 items-center gap-1.5 px-2">
          <Search className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search files…"
            className="w-full bg-transparent text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
          />
          {search && (
            <button
              type="button"
              onClick={() => setSearch("")}
              className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-3 w-3" />
            </button>
          )}
        </div>
      </div>

      {/* Tree or Search Results */}
      <div className="min-h-0 flex-1 overflow-y-auto pb-2">
        {!isTauriRuntime() ? (
          <div className="px-3 py-3 text-[11.5px] leading-snug text-[var(--text-secondary)]">
            Open the desktop app to browse your real project filesystem and Git status.
          </div>
        ) : rootError ? (
          <div className="px-3 py-2 text-[11px] text-[var(--error)]">{rootError}</div>
        ) : search.trim() ? (
          searching ? (
            <div className="flex items-center gap-1.5 px-3 py-2 text-[11.5px] text-[var(--text-secondary)]">
              <Loader2 className="h-3 w-3 animate-spin" /> Searching…
            </div>
          ) : uniqueSearchFiles.length === 0 ? (
            <div className="px-3 py-2 text-[11.5px] text-[var(--text-secondary)]">
              No matching files found.
            </div>
          ) : (
            <div className="space-y-0.5">
              {uniqueSearchFiles.map((hit) => {
                const name = hit.path.split("/").pop() || hit.path;
                const badge = gitBadge(gitMap.get(hit.path));
                return (
                  <button
                    key={hit.path}
                    type="button"
                    onClick={() => onSelectFile(hit.path)}
                    className="flex w-full flex-col px-3 py-1.5 text-left transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <div className="flex items-center gap-1.5">
                      {fileIcon(name)}
                      <span className="truncate text-[12px] font-medium text-[var(--text-primary)]">
                        {name}
                      </span>
                      {badge && (
                        <span className={cn("ml-auto font-mono text-[10px] font-semibold", badge.cls)}>
                          {badge.label}
                        </span>
                      )}
                    </div>
                    <span className="truncate pl-5 font-mono text-[10px] text-[var(--text-secondary)]">
                      {hit.path}:{hit.line}
                    </span>
                  </button>
                );
              })}
            </div>
          )
        ) : (
          renderNodes("", 0)
        )}
      </div>
    </div>
  );
}
