import { useCallback, useEffect, useMemo, useState } from "react";
import {
  FileCode2,
  FilePlus2,
  Folder,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  Layers,
  RefreshCw,
  Save,
  Search,
  Trash2,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  FileEntry,
  GitBranchList,
  GitDiffSnapshot,
  GitWorktreeEntry,
  WorkspaceSearchHit,
} from "../../lib/types";
import { cn } from "../../lib/utils";

export function ProjectWorkspace() {
  const { projects, activeProjectId, askConfirm, pushToast } = useAppStore();

  const [currentDir, setCurrentDir] = useState("");
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [editorContent, setEditorContent] = useState("");
  const [dirty, setDirty] = useState(false);

  const [searchQuery, setSearchQuery] = useState("");
  const [searchHits, setSearchHits] = useState<WorkspaceSearchHit[]>([]);
  const [searching, setSearching] = useState(false);

  const [branches, setBranches] = useState<GitBranchList | null>(null);
  const [worktrees, setWorktrees] = useState<GitWorktreeEntry[]>([]);
  const [gitSnap, setGitSnap] = useState<GitDiffSnapshot | null>(null);
  const [newBranchName, setNewBranchName] = useState("");
  const [commitMsg, setCommitMsg] = useState("");
  const [newFilePath, setNewFilePath] = useState("");

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const refreshAll = useCallback(async () => {
    if (!isTauriRuntime() || !activeProjectId) return;
    const [dir, br, wt, diff] = await Promise.all([
      alphaIpc.listWorkspaceDir(activeProjectId, currentDir).catch(() => []),
      alphaIpc.gitListProjectBranches(activeProjectId).catch(() => null),
      alphaIpc.gitListProjectWorktrees(activeProjectId).catch(() => []),
      alphaIpc.getWorkspaceGitDiff(activeProjectId, null, false).catch(() => null),
    ]);
    setEntries(dir);
    setBranches(br);
    setWorktrees(wt);
    setGitSnap(diff);
  }, [activeProjectId, currentDir]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  const openFile = async (relPath: string) => {
    if (!activeProjectId || !isTauriRuntime()) return;
    try {
      const res = await alphaIpc.readWorkspaceFile(activeProjectId, relPath);
      setSelectedPath(relPath);
      setEditorContent(res.content);
      setDirty(false);
    } catch (err) {
      pushToast({ tone: "error", title: "Could not open file", description: String(err) });
    }
  };

  const handleSave = async () => {
    if (!activeProjectId || !selectedPath) return;
    try {
      await alphaIpc.writeWorkspaceFile(activeProjectId, selectedPath, editorContent);
      setDirty(false);
      pushToast({ tone: "success", title: `Saved ${selectedPath}` });
      await refreshAll();
    } catch (err) {
      pushToast({ tone: "error", title: "Save failed", description: String(err) });
    }
  };

  const handleCreateFile = async () => {
    const clean = newFilePath.trim();
    if (!activeProjectId || !clean) return;
    try {
      await alphaIpc.writeWorkspaceFile(activeProjectId, clean, "");
      setNewFilePath("");
      await refreshAll();
      await openFile(clean);
      pushToast({ tone: "success", title: `Created ${clean}` });
    } catch (err) {
      pushToast({ tone: "error", title: "Create file failed", description: String(err) });
    }
  };

  const handleDeleteSelected = () => {
    if (!activeProjectId || !selectedPath) return;
    const pathToDelete = selectedPath;
    askConfirm({
      title: "Delete workspace file?",
      description: `Permanently delete ${pathToDelete}?`,
      confirmLabel: "Delete",
      danger: true,
      onConfirm: async () => {
        await alphaIpc.deleteWorkspaceFile(activeProjectId, pathToDelete);
        setSelectedPath(null);
        setEditorContent("");
        setDirty(false);
        await refreshAll();
      },
    });
  };

  const handleSearch = async () => {
    if (!activeProjectId || !searchQuery.trim() || !isTauriRuntime()) return;
    setSearching(true);
    try {
      const hits = await alphaIpc.searchWorkspaceFiles(activeProjectId, searchQuery.trim(), 60);
      setSearchHits(hits);
    } catch (err) {
      pushToast({ tone: "error", title: "Search failed", description: String(err) });
    } finally {
      setSearching(false);
    }
  };

  const handleSwitchBranch = async (branch: string, create = false) => {
    if (!activeProjectId || !branch.trim()) return;
    try {
      await alphaIpc.gitCheckoutProjectBranch(activeProjectId, branch.trim(), create);
      setNewBranchName("");
      pushToast({ tone: "success", title: `Checked out ${branch}` });
      await refreshAll();
    } catch (err) {
      pushToast({ tone: "error", title: "Branch checkout failed", description: String(err) });
    }
  };

  const handleCommit = async () => {
    if (!activeProjectId || !commitMsg.trim()) return;
    try {
      await alphaIpc.gitCommitChanges(activeProjectId, commitMsg.trim());
      setCommitMsg("");
      pushToast({ tone: "success", title: "Committed changes" });
      await refreshAll();
    } catch (err) {
      pushToast({ tone: "error", title: "Commit failed", description: String(err) });
    }
  };

  if (!activeProject) {
    return (
      <div className="flex h-full flex-1 items-center justify-center p-6">
        <div className="swiss-panel max-w-md rounded-[var(--radius-md)] p-6 text-center">
          <FolderOpen className="mx-auto mb-3 h-8 w-8 text-[var(--accent)]" />
          <div className="text-[15px] font-semibold text-[var(--text-primary)]">
            No Workspace Selected
          </div>
          <p className="mt-1 text-[12.5px] text-[var(--text-secondary)]">
            Select or add a workspace folder under <strong>All Workspaces</strong> in the left
            sidebar to browse files, edit code, search, switch Git branches, and inspect worktrees.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-1 flex-col overflow-hidden px-4 py-3 gap-3">
      {/* Project + Git Branch & Worktree Bar */}
      <div className="swiss-panel flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-md)] px-3.5 py-2.5">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[13.5px] font-semibold text-[var(--text-primary)]">
            {activeProject.name}
          </span>
          {branches && (
            <div className="flex items-center gap-1.5">
              <GitBranch className="h-3.5 w-3.5 text-[var(--accent)]" />
              <select
                aria-label="Switch git branch"
                value={branches.current}
                onChange={(e) => void handleSwitchBranch(e.target.value, false)}
                className="h-7.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2.5 font-mono text-[11px] outline-none"
              >
                {branches.local.map((b) => (
                  <option key={b} value={b}>
                    {b}
                  </option>
                ))}
              </select>
              <input
                value={newBranchName}
                onChange={(e) => setNewBranchName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && newBranchName.trim()) {
                    void handleSwitchBranch(newBranchName, true);
                  }
                }}
                placeholder="New branch…"
                className="h-7.5 w-28 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2.5 font-mono text-[11px] outline-none focus:border-[var(--accent)]"
              />
            </div>
          )}
          {worktrees.length > 0 && (
            <span className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-2.5 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
              <Layers className="h-3 w-3 text-[var(--accent)]" />
              {worktrees.length} worktree{worktrees.length === 1 ? "" : "s"}
            </span>
          )}
        </div>

        <button
          type="button"
          onClick={() => void refreshAll()}
          className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1 text-[11.5px] font-medium cursor-pointer"
        >
          <RefreshCw className="h-3 w-3" /> Sync
        </button>
      </div>

      {/* Main Split: Explorer/Search + File Editor */}
      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-12">
        {/* Left: Files + Search + Worktrees */}
        <div className="swiss-panel flex min-h-0 flex-col overflow-hidden rounded-[var(--radius-md)] p-3 lg:col-span-4 space-y-2.5">
          {/* Code search */}
          <div className="flex gap-1.5">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-secondary)]" />
              <input
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleSearch();
                }}
                placeholder="Search workspace code…"
                className="h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] pl-8 pr-2.5 text-[11.5px] outline-none focus:border-[var(--accent)]"
              />
            </div>
            <button
              type="button"
              disabled={searching}
              onClick={() => void handleSearch()}
              className="btn-secondary rounded-[var(--radius-sm)] px-2.5 text-[11px] font-medium cursor-pointer"
            >
              Find
            </button>
          </div>

          {searchHits.length > 0 && (
            <div className="max-h-36 space-y-1 overflow-y-auto rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] p-2">
              <div className="flex items-center justify-between font-mono text-[10px] text-[var(--text-secondary)]">
                <span>{searchHits.length} hits</span>
                <button
                  type="button"
                  onClick={() => setSearchHits([])}
                  className="text-[var(--accent)] cursor-pointer"
                >
                  Clear
                </button>
              </div>
              {searchHits.map((h, i) => (
                <button
                  key={`${h.path}-${h.line_number}-${i}`}
                  type="button"
                  onClick={() => void openFile(h.path)}
                  className="block w-full truncate rounded px-1.5 py-0.5 text-left font-mono text-[10.5px] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <span className="text-[var(--accent)]">{h.path}</span>
                  {h.line_number > 0 && <span className="text-[var(--text-secondary)]">:{h.line_number}</span>}
                </button>
              ))}
            </div>
          )}

          {/* Create new file */}
          <div className="flex gap-1.5">
            <input
              value={newFilePath}
              onChange={(e) => setNewFilePath(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleCreateFile();
              }}
              placeholder="New file path (e.g. src/note.md)"
              className="h-7.5 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-2.5 font-mono text-[11px] outline-none focus:border-[var(--accent)]"
            />
            <button
              type="button"
              onClick={() => void handleCreateFile()}
              title="Create file"
              aria-label="Create file"
              className="btn-secondary flex h-7.5 w-7.5 items-center justify-center rounded-[var(--radius-sm)] text-[var(--accent)] cursor-pointer"
            >
              <FilePlus2 className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* Directory navigation */}
          {currentDir && (
            <button
              type="button"
              onClick={() => {
                const parts = currentDir.split("/").filter(Boolean);
                parts.pop();
                setCurrentDir(parts.join("/"));
              }}
              className="text-left font-mono text-[11px] text-[var(--accent)] hover:underline cursor-pointer"
            >
              ← .. ({currentDir})
            </button>
          )}

          <div className="flex-1 space-y-0.5 overflow-y-auto">
            {entries.map((entry) => (
              <button
                key={entry.path}
                type="button"
                onClick={() => {
                  if (entry.is_dir) setCurrentDir(entry.path);
                  else void openFile(entry.path);
                }}
                className={cn(
                  "flex w-full items-center gap-2 rounded-[8px] px-2 py-1 text-left font-mono text-[11px] cursor-pointer",
                  selectedPath === entry.path
                    ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                    : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                )}
              >
                {entry.is_dir ? (
                  <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                ) : (
                  <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                )}
                <span className="truncate">{entry.name}</span>
              </button>
            ))}
          </div>

          {/* Worktree list */}
          {worktrees.length > 0 && (
            <div className="border-t border-[var(--border-subtle)] pt-2">
              <div className="type-eyebrow mb-1">Git Worktrees</div>
              <div className="max-h-24 space-y-1 overflow-y-auto">
                {worktrees.map((wt) => (
                  <div
                    key={wt.path}
                    className="truncate font-mono text-[10px] text-[var(--text-secondary)]"
                    title={wt.path}
                  >
                    <span className="font-semibold text-[var(--text-primary)]">{wt.branch || "HEAD"}</span>{" "}
                    · {wt.head}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>

        {/* Right: Code Editor + Quick Git Commit */}
        <div className="swiss-panel flex min-h-0 flex-col overflow-hidden rounded-[var(--radius-md)] lg:col-span-8">
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3.5 py-2">
            <span className="truncate font-mono text-[11.5px] font-semibold text-[var(--text-primary)]">
              {selectedPath || "Select a file to inspect or edit"}
              {dirty && <span className="ml-1.5 text-[var(--accent)]">●</span>}
            </span>
            {selectedPath && (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={!dirty}
                  onClick={() => void handleSave()}
                  className="btn-primary inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] px-3 text-[11px] font-semibold cursor-pointer disabled:cursor-not-allowed"
                >
                  <Save className="h-3 w-3" /> Save
                </button>
                <button
                  type="button"
                  onClick={handleDeleteSelected}
                  aria-label="Delete file"
                  className="rounded-[var(--radius-sm)] p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            )}
          </div>

          <textarea
            value={editorContent}
            onChange={(e) => {
              setEditorContent(e.target.value);
              setDirty(true);
            }}
            readOnly={!selectedPath}
            placeholder="Open any workspace file on the left to inspect or edit safely within workspace boundaries."
            className="flex-1 resize-none bg-transparent p-3.5 font-mono text-[12px] leading-[1.6] text-[var(--text-primary)] focus:outline-none"
          />

          {gitSnap && gitSnap.files.length > 0 && (
            <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] px-3.5 py-2">
              <span className="font-mono text-[10.5px] text-[var(--text-secondary)]">
                {gitSnap.files.length} changed
              </span>
              <input
                value={commitMsg}
                onChange={(e) => setCommitMsg(e.target.value)}
                placeholder="Commit staged changes…"
                className="h-7.5 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3 text-[11.5px] outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                disabled={!commitMsg.trim()}
                onClick={() => void handleCommit()}
                className="btn-primary inline-flex h-7.5 items-center gap-1 rounded-[var(--radius-sm)] px-3 text-[11px] font-semibold cursor-pointer disabled:cursor-not-allowed"
              >
                <GitCommitHorizontal className="h-3.5 w-3.5" /> Commit
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
