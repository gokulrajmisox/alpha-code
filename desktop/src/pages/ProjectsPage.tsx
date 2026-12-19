import { useMemo, useState } from "react";
import { Archive, FolderGit2, FolderPlus, Pin, Plus, Search, Trash2, X } from "lucide-react";
import { AnimatedContent, SpotlightCard } from "../components/alpha-motion";
import { Button, EmptyState, Input, PageHeader, ProgressBar, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import type { ProjectRecord } from "../lib/types";
import { cn, formatRelativeTime, friendlyProjectStatus } from "../lib/utils";

type FilterMode = "all" | "pinned" | "archived";

export default function ProjectsPage() {
  const { projects, openProject, refreshProjects, refreshActivity, pushToast, askConfirm } = useAppStore();
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<FilterMode>("all");
  const [modalMode, setModalMode] = useState<"create" | "import" | null>(null);
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [description, setDescription] = useState("");
  const [initGit, setInitGit] = useState(true);
  const [busy, setBusy] = useState(false);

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
      description: "Your files on disk will NOT be deleted. This only removes the project entry from ALPHA CODE.",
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
    <div className="mx-auto max-w-6xl px-6 py-8">
      <PageHeader
        eyebrow="Workspace"
        title="Projects"
        description="Manage local repositories, open workspaces, and track real task progress."
        actions={
          <>
            <Button variant="secondary" onClick={() => setModalMode("import")}>
              <FolderPlus className="h-4 w-4" aria-hidden="true" />
              Import repository
            </Button>
            <Button variant="primary" onClick={() => setModalMode("create")}>
              <Plus className="h-4 w-4" aria-hidden="true" />
              New project
            </Button>
          </>
        }
      />

      {/* Search & Filter bar */}
      <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
        <div className="relative w-full max-w-sm">
          <Search className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-[var(--text-tertiary)]" aria-hidden="true" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter by name, path, branch, or stack…"
            className="pl-9"
            aria-label="Filter projects"
          />
        </div>
        <div className="inline-flex rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] p-0.5">
          {(["all", "pinned", "archived"] as FilterMode[]).map((f) => (
            <button
              key={f}
              type="button"
              onClick={() => setFilter(f)}
              className={cn(
                "rounded-[6px] px-3 py-1 text-[12px] font-medium capitalize transition-colors cursor-pointer",
                filter === f
                  ? "bg-[var(--bg-active)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              )}
            >
              {f}
            </button>
          ))}
        </div>
      </div>

      {/* Gallery */}
      {filtered.length === 0 ? (
        <EmptyState
          icon={<FolderGit2 className="h-5 w-5" aria-hidden="true" />}
          title={query ? "No projects match your filter" : filter === "archived" ? "No archived projects" : "No projects yet"}
          description={
            query
              ? "Try a different keyword or clear the search box."
              : "Import an existing Git folder on your computer or create a fresh project directory."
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
        <AnimatedContent className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
          {filtered.map((p) => {
            const st = friendlyProjectStatus(p.status);
            const pct = p.tasks_total > 0 ? Math.round((p.tasks_completed / p.tasks_total) * 100) : 0;
            return (
              <SpotlightCard
                key={p.id}
                as="article"
                onClick={() => openProject(p.id)}
                className="group flex flex-col justify-between rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4 transition-colors hover:border-[var(--border-strong)] cursor-pointer"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <h3 className="flex items-center gap-1.5 truncate text-[15px] font-medium text-[var(--text-primary)]">
                        {p.pinned && <Pin className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
                        <span className="truncate">{p.name}</span>
                      </h3>
                      <p className="mt-0.5 truncate font-mono text-[11.5px] text-[var(--text-tertiary)]" title={p.path}>
                        {p.repository ?? p.path}
                      </p>
                    </div>
                    <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
                  </div>

                  {p.description && (
                    <p className="mt-2.5 line-clamp-2 text-[12.5px] text-[var(--text-secondary)]">
                      {p.description}
                    </p>
                  )}

                  {p.tech_stack.length > 0 && (
                    <div className="mt-3 flex flex-wrap gap-1.5">
                      {p.tech_stack.slice(0, 4).map((tech) => (
                        <span
                          key={tech}
                          className="rounded-[5px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]"
                        >
                          {tech}
                        </span>
                      ))}
                    </div>
                  )}
                </div>

                <div className="mt-4 space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
                  {p.tasks_total > 0 && (
                    <div className="space-y-1">
                      <div className="flex justify-between text-[11px] text-[var(--text-tertiary)]">
                        <span>
                          {p.tasks_completed} / {p.tasks_total} tasks
                        </span>
                        <span className="font-mono">{pct}%</span>
                      </div>
                      <ProgressBar value={pct} tone={st.tone} />
                    </div>
                  )}
                  <div className="flex items-center justify-between gap-2 text-[11.5px] text-[var(--text-tertiary)]">
                    <span className="truncate font-mono">
                      {p.branch ?? "no git"} · {formatRelativeTime(p.last_activity)}
                    </span>
                    <div className="flex items-center gap-0.5">
                      <button
                        type="button"
                        onClick={(e) => void togglePin(p, e)}
                        aria-label={p.pinned ? "Unpin project" : "Pin project"}
                        title={p.pinned ? "Unpin" : "Pin"}
                        className={cn(
                          "rounded p-1 hover:bg-[var(--bg-hover)] cursor-pointer",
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
                        className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        <Archive className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={(e) => removeProject(p, e)}
                        aria-label="Remove project"
                        title="Remove from list"
                        className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--error-soft)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                    </div>
                  </div>
                </div>
              </SpotlightCard>
            );
          })}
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
            className="relative z-10 w-full max-w-md rounded-[var(--radius-lg)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-5"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <div className="mb-4 flex items-center justify-between">
              <h2 className="text-[17px] font-medium text-[var(--text-primary)]">
                {modalMode === "create" ? "Create a new project" : "Import existing repository"}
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
                <label className="mb-1 block text-[12.5px] font-medium text-[var(--text-secondary)]">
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
                <label className="mb-1 block text-[12.5px] font-medium text-[var(--text-secondary)]">
                  Local folder path
                </label>
                <Input
                  value={path}
                  onChange={(e) => setPath(e.target.value)}
                  placeholder="D:\projects\my-app"
                  required
                />
              </div>

              {modalMode === "create" && (
                <>
                  <div>
                    <label className="mb-1 block text-[12.5px] font-medium text-[var(--text-secondary)]">
                      Short description (optional)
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
