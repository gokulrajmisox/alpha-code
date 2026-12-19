import { useEffect, useMemo, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { Archive, ArrowUpRight, Copy, FolderGit2, FolderOpen, FolderPlus, MoreHorizontal, Pin, Plus, Search, Terminal, Trash2, X } from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { Button, EmptyState, Input, PageHeader, ProgressBar, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type { ProjectRecord } from "../lib/types";
import { cn, formatRelativeTime, friendlyProjectStatus } from "../lib/utils";

type FilterMode = "all" | "pinned" | "archived";

export default function ProjectsPage() {
  const {
    projects,
    openProject,
    refreshProjects,
    refreshActivity,
    projectsModalRequest,
    requestProjectsModal,
    pushToast,
    askConfirm,
  } = useAppStore();
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<FilterMode>("all");
  const [modalMode, setModalMode] = useState<"create" | "import" | null>(null);
  const [menuProjectId, setMenuProjectId] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [description, setDescription] = useState("");
  const [initGit, setInitGit] = useState(true);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (projectsModalRequest) {
      setModalMode(projectsModalRequest);
      requestProjectsModal(null);
    }
  }, [projectsModalRequest, requestProjectsModal]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return projects
      .filter((p) => {
        if (filter === "archived") return p.archived;
        if (p.archived) return false;
        if (filter === "pinned") return p.pinned;
        return true;
      })
      .filter((p) => {
        if (!q) return true;
        return (
          p.name.toLowerCase().includes(q) ||
          p.path.toLowerCase().includes(q) ||
          (p.branch ?? "").toLowerCase().includes(q) ||
          p.tech_stack.some((t) => t.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.last_activity.localeCompare(a.last_activity));
  }, [projects, query, filter]);

  const closeModal = () => {
    setModalMode(null);
    setName("");
    setPath("");
    setDescription("");
    setInitGit(true);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!path.trim() || (modalMode === "create" && !name.trim())) return;
    setBusy(true);
    try {
      const record =
        modalMode === "create"
          ? await alphaIpc.createProject({
              name: name.trim(),
              path: path.trim(),
              description: description.trim() || undefined,
              initialize_git: initGit,
            })
          : await alphaIpc.importProject(path.trim(), name.trim() || undefined);
      await Promise.all([refreshProjects(), refreshActivity()]);
      pushToast({
        title: modalMode === "create" ? "Project created" : "Repository imported",
        description: record.name,
        tone: "success",
      });
      closeModal();
      openProject(record.id);
    } catch (err) {
      pushToast({ title: "Could not save project", description: String(err), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const togglePin = async (p: ProjectRecord, e: React.MouseEvent) => {
    e.stopPropagation();
    try {
      await alphaIpc.updateProjectFlags(p.id, { pinned: !p.pinned });
      await refreshProjects();
    } catch (err) {
      pushToast({ title: "Could not update project", description: String(err), tone: "error" });
    }
  };

  const toggleArchive = async (p: ProjectRecord, e: React.MouseEvent) => {
    e.stopPropagation();
    const nextArchived = !p.archived;
    try {
      await alphaIpc.updateProjectFlags(p.id, { archived: nextArchived });
      await refreshProjects();
      pushToast({
        title: nextArchived ? "Project archived" : "Project restored",
        description: p.name,
        tone: "info",
        undoLabel: "Undo",
        onUndo: async () => {
          await alphaIpc.updateProjectFlags(p.id, { archived: !nextArchived });
          await refreshProjects();
        },
      });
    } catch (err) {
      pushToast({ title: "Could not archive project", description: String(err), tone: "error" });
    }
  };

  const removeProject = (p: ProjectRecord, e: React.MouseEvent) => {
    e.stopPropagation();
    askConfirm({
      title: `Remove "${p.name}" from list?`,
      description: "Your files on disk will NOT be deleted. This only removes the entry from ALPHA CODE.",
      confirmLabel: "Remove",
      danger: true,
      onConfirm: async () => {
        await alphaIpc.removeProject(p.id);
        await refreshProjects();
        pushToast({ title: "Removed from project list", description: p.name, tone: "info" });
      },
    });
  };

  return (
    <div className="mx-auto max-w-[1040px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="Workspaces"
        title="Projects"
        description="Local repositories indexed for task dispatch, inspection, and verification."
        actions={
          <>
            <Button variant="secondary" onClick={() => setModalMode("import")}>
              <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
              Import repository
            </Button>
            <Button variant="primary" onClick={() => setModalMode("create")}>
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              New project
            </Button>
          </>
        }
      />

      {/* Minimal inline filter strip */}
      <div className="mb-6 flex flex-wrap items-center justify-between gap-4">
        <div className="relative w-full max-w-[320px]">
          <Search className="pointer-events-none absolute left-2.5 top-[9px] h-3.5 w-3.5 text-[var(--text-tertiary)]" aria-hidden="true" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter name, path, branch, or stack…"
            className="pl-8"
            aria-label="Filter projects"
          />
        </div>
        <div className="flex items-center gap-4 border-b border-[var(--border-subtle)]" role="tablist" aria-label="Filter projects by state">
          {(["all", "pinned", "archived"] as FilterMode[]).map((f) => {
            const active = filter === f;
            return (
              <button
                key={f}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setFilter(f)}
                className={cn(
                  "relative pb-2 text-[12.5px] capitalize transition-colors cursor-pointer",
                  active ? "font-medium text-[var(--text-primary)]" : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {f}
                {active && (
                  <span className="absolute inset-x-0 -bottom-px h-[1.5px] bg-[var(--accent)]" aria-hidden="true" />
                )}
              </button>
            );
          })}
        </div>
      </div>

      {/* Editorial Ledger Table */}
      {filtered.length === 0 ? (
        <EmptyState
          icon={<FolderGit2 className="h-4 w-4" aria-hidden="true" />}
          title={
            query
              ? "No projects match your filter"
              : filter === "archived"
                ? "No archived projects"
                : "No projects added yet"
          }
          description={
            query
              ? "Try a different keyword or clear the filter input."
              : "Import an existing Git folder on this machine or initialize a new project workspace."
          }
          action={
            !query && filter !== "archived" ? (
              <div className="flex gap-2">
                <Button variant="secondary" onClick={() => setModalMode("import")}>
                  Import repository
                </Button>
                <Button variant="primary" onClick={() => setModalMode("create")}>
                  New project
                </Button>
              </div>
            ) : undefined
          }
        />
      ) : (
        <AnimatedContent>
          <div className="hidden grid-cols-[minmax(0,2fr)_140px_110px_96px_138px] gap-4 border-b border-[var(--border)] pb-2 text-[11px] font-mono uppercase tracking-[0.1em] text-[var(--text-tertiary)] md:grid">
            <span>Workspace</span>
            <span>Branch</span>
            <span>Status</span>
            <span className="text-right">Updated</span>
            <span className="text-right">Actions</span>
          </div>
          <ul className="divide-y divide-[var(--border-subtle)] border-b border-[var(--border-subtle)]">
            {filtered.map((p) => {
              const st = friendlyProjectStatus(p.status);
              const pct = p.tasks_total > 0 ? Math.round((p.tasks_completed / p.tasks_total) * 100) : null;
              return (
                <li key={p.id}>
                  <div
                    role="button"
                    tabIndex={0}
                    onClick={() => openProject(p.id)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setMenuProjectId(p.id);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        openProject(p.id);
                      }
                    }}
                    className="relative group grid grid-cols-1 items-center gap-3 py-3.5 px-2 -mx-2 rounded-[var(--radius-sm)] transition-colors hover:bg-[var(--bg-surface)] md:grid-cols-[minmax(0,2fr)_140px_110px_96px_138px] md:gap-4 cursor-pointer"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        {p.pinned && <Pin className="h-3 w-3 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
                        <span className="truncate text-[14px] font-medium text-[var(--text-primary)]">
                          {p.name}
                        </span>
                        <ArrowUpRight className="h-3 w-3 shrink-0 text-[var(--text-tertiary)] opacity-0 group-hover:opacity-100 group-hover:text-[var(--accent)] transition-opacity" aria-hidden="true" />
                      </div>
                      <p className="mt-0.5 truncate font-mono text-[11.5px] text-[var(--text-tertiary)]" title={p.path}>
                        {p.repository ?? p.path}
                      </p>
                      {pct != null && (
                        <div className="mt-2 max-w-[200px] flex items-center gap-2">
                          <ProgressBar value={pct} tone="accent" />
                          <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{pct}%</span>
                        </div>
                      )}
                    </div>

                    <div className="truncate font-mono text-[11.5px] text-[var(--text-secondary)]">
                      {p.branch ?? "—"}
                    </div>

                    <div>
                      <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                    </div>

                    <div className="font-mono text-[11.5px] text-[var(--text-tertiary)] md:text-right">
                      {formatRelativeTime(p.last_activity)}
                    </div>

                    <div className="flex items-center gap-0.5 md:justify-end">
                      <button
                        type="button"
                        onClick={(e) => void togglePin(p, e)}
                        aria-label={p.pinned ? "Unpin project" : "Pin project"}
                        title={p.pinned ? "Unpin" : "Pin"}
                        className={cn(
                          "rounded p-1.5 hover:bg-[var(--bg-elevated)] cursor-pointer transition-colors",
                          p.pinned ? "text-[var(--accent)]" : "text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
                        )}
                      >
                        <Pin className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={(e) => void toggleArchive(p, e)}
                        aria-label={p.archived ? "Restore project" : "Archive project"}
                        title={p.archived ? "Restore" : "Archive"}
                        className="rounded p-1.5 text-[var(--text-tertiary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
                      >
                        <Archive className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={(e) => removeProject(p, e)}
                        aria-label="Remove project"
                        title="Remove from list"
                        className="rounded p-1.5 text-[var(--text-tertiary)] hover:bg-[var(--error-soft)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          setMenuProjectId((curr) => (curr === p.id ? null : p.id));
                        }}
                        aria-label={`More actions for ${p.name}`}
                        aria-expanded={menuProjectId === p.id}
                        className="rounded p-1.5 text-[var(--text-tertiary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
                      >
                        <MoreHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                      {menuProjectId === p.id && (
                        <>
                          <div
                            className="fixed inset-0 z-30"
                            onClick={(e) => {
                              e.stopPropagation();
                              setMenuProjectId(null);
                            }}
                            aria-hidden="true"
                          />
                          <div
                            role="menu"
                            aria-label={`Actions for ${p.name}`}
                            onClick={(e) => e.stopPropagation()}
                            className="absolute right-2 top-[calc(100%-4px)] z-40 w-44 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-1 text-[12px]"
                            style={{ boxShadow: "var(--shadow-lg)" }}
                          >
                            <button
                              type="button"
                              role="menuitem"
                              onClick={() => {
                                setMenuProjectId(null);
                                openProject(p.id);
                              }}
                              className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                            >
                              <ArrowUpRight className="h-3.5 w-3.5 text-[var(--text-tertiary)]" aria-hidden="true" />
                              Open workspace
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              onClick={() => {
                                setMenuProjectId(null);
                                void alphaIpc.openProjectFolder(p.id).catch((err) =>
                                  pushToast({ title: "Could not open folder", description: String(err), tone: "error" })
                                );
                              }}
                              className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2.5 py-1.5 text-left text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                            >
                              <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                              Open folder
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              onClick={() => {
                                setMenuProjectId(null);
                                void alphaIpc.launchTerminalInProject(p.id).catch((err) =>
                                  pushToast({ title: "Could not open terminal", description: String(err), tone: "error" })
                                );
                              }}
                              className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2.5 py-1.5 text-left text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                            >
                              <Terminal className="h-3.5 w-3.5" aria-hidden="true" />
                              Open terminal
                            </button>
                            <button
                              type="button"
                              role="menuitem"
                              onClick={() => {
                                setMenuProjectId(null);
                                void navigator.clipboard
                                  .writeText(p.path)
                                  .then(() => pushToast({ title: "Path copied", tone: "info" }))
                                  .catch(() => {});
                              }}
                              className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2.5 py-1.5 text-left text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                            >
                              <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                              Copy path
                            </button>
                          </div>
                        </>
                      )}
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>
        </AnimatedContent>
      )}

      {/* Guided Create / Import Modal */}
      {modalMode && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={modalMode === "create" ? "Create project" : "Import repository"}
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
        >
          <div className="fixed inset-0 bg-[var(--bg-overlay)]" onClick={closeModal} aria-hidden="true" />
          <form
            onSubmit={handleSubmit}
            className="relative z-10 w-full max-w-md rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg-composer)] p-5"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <div className="mb-4 flex items-center justify-between border-b border-[var(--border-subtle)] pb-3">
              <h2 className="text-[16px] font-medium text-[var(--text-primary)]">
                {modalMode === "create" ? "Create project" : "Import repository"}
              </h2>
              <button
                type="button"
                onClick={closeModal}
                aria-label="Close dialog"
                className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="space-y-3.5">
              <div>
                <label className="mb-1 block text-[12px] text-[var(--text-secondary)]">
                  Project name {modalMode === "import" && "(optional)"}
                </label>
                <Input
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder={modalMode === "create" ? "My Application" : "Defaults to folder name"}
                  required={modalMode === "create"}
                />
              </div>

              <div>
                <label className="mb-1 block text-[12px] text-[var(--text-secondary)]">
                  Local folder path
                </label>
                <div className="flex gap-2">
                  <Input
                    value={path}
                    onChange={(e) => setPath(e.target.value)}
                    placeholder="D:\projects\my-app"
                    required
                  />
                  {isTauriRuntime() && (
                    <Button
                      variant="secondary"
                      onClick={() => {
                        void openNativeDialog({
                          directory: true,
                          multiple: false,
                          title: modalMode === "create" ? "Select project directory" : "Select repository folder",
                        })
                          .then((picked) => {
                            if (typeof picked === "string" && picked.trim()) {
                              setPath(picked);
                              if (!name.trim()) {
                                const parts = picked.replace(/[\\/]+$/, "").split(/[\\/]/);
                                const base = parts[parts.length - 1];
                                if (base) setName(base);
                              }
                            }
                          })
                          .catch((err) =>
                            pushToast({ title: "Could not open folder picker", description: String(err), tone: "error" })
                          );
                      }}
                    >
                      <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                      Browse
                    </Button>
                  )}
                </div>
              </div>

              {modalMode === "create" && (
                <>
                  <div>
                    <label className="mb-1 block text-[12px] text-[var(--text-secondary)]">
                      Description (optional)
                    </label>
                    <Input
                      value={description}
                      onChange={(e) => setDescription(e.target.value)}
                      placeholder="What are you building?"
                    />
                  </div>
                  <label className="flex items-center gap-2 text-[12.5px] text-[var(--text-secondary)] cursor-pointer">
                    <input
                      type="checkbox"
                      checked={initGit}
                      onChange={(e) => setInitGit(e.target.checked)}
                      className="accent-[var(--accent)]"
                    />
                    Initialize a Git repository automatically
                  </label>
                </>
              )}
            </div>

            <div className="mt-5 flex justify-end gap-2">
              <Button variant="secondary" onClick={closeModal}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={busy}>
                {busy ? "Working…" : modalMode === "create" ? "Create project" : "Import"}
              </Button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
