import { useEffect, useMemo, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import {
  Archive,
  Bookmark,
  Bot,
  ChevronDown,
  ChevronRight,
  Command,
  FolderOpen,
  FolderPlus,
  Globe,
  PanelLeftClose,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Trash2,
  User,
  X,
} from "lucide-react";
import { AlphaMark, AlphaVisionMark } from "../components/brand/AlphaMark";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";
import { cn } from "../lib/utils";

interface LeftWorkspaceRailProps {
  onOpenCommandPalette: () => void;
  onCloseMobileDrawer?: () => void;
}

interface UnifiedSessionItem {
  id: string;
  kind: "daemon" | "local";
  title: string;
  subtitle: string;
  timestampMs: number;
  relativeTime: string;
  pinned: boolean;
  archived: boolean;
  live: boolean;
  active: boolean;
}

interface ContextMenuState {
  x: number;
  y: number;
  item: UnifiedSessionItem;
}

function parseTimestampMs(raw: string | null | undefined): number {
  if (!raw) return Date.now();
  const parsed = Date.parse(raw);
  return Number.isFinite(parsed) ? parsed : Date.now();
}

function formatRelative(ms: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 90) return "Now";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}m`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h`;
  const days = Math.floor(hrs / 24);
  if (days < 7) return `${days}d`;
  return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

function dateBucket(ms: number): "today" | "yesterday" | "older" {
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startYesterday = startToday - 86_400_000;
  if (ms >= startToday) return "today";
  if (ms >= startYesterday) return "yesterday";
  return "older";
}

export function LeftWorkspaceRail({
  onOpenCommandPalette,
  onCloseMobileDrawer,
}: LeftWorkspaceRailProps) {
  const {
    projects,
    activeProjectId,
    setActiveProjectId,
    refreshProjects,
    conversations,
    activeConversationId,
    selectConversation,
    createNewChat,
    renameConversation,
    archiveConversation,
    deleteConversation,
    askConfirm,
    pushToast,
    overview,
    agents,
  } = useAppStore();
  const daemon = useDaemonStore();
  const {
    toggleLeftCollapsed,
    openSettings,
    setWorkspaceMode,
    setVisionDrawerOpen,
    visionDrawerOpen,
  } = useLayout();

  const [query, setQuery] = useState("");
  const [projectMenuOpen, setProjectMenuOpen] = useState(false);
  const [archivedOpen, setArchivedOpen] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [connecting, setConnecting] = useState(false);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    window.addEventListener("click", close);
    window.addEventListener("contextmenu", close);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("contextmenu", close);
    };
  }, [contextMenu]);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const normalizedQuery = query.trim().toLowerCase();

  const allSessions = useMemo<UnifiedSessionItem[]>(() => {
    const out: UnifiedSessionItem[] = [];
    for (const s of daemon.sharedSessions) {
      const ts = parseTimestampMs(s.last_active_at || s.updated_at || s.created_at);
      out.push({
        id: s.id,
        kind: "daemon",
        title: s.title || s.short_name || `Session ${s.id.slice(0, 8)}`,
        subtitle: s.model ? `${formatRelative(ts)} · ${s.model}` : formatRelative(ts),
        timestampMs: ts,
        relativeTime: formatRelative(ts),
        pinned: s.saved,
        archived: s.archived,
        live: s.is_live,
        active: !visionDrawerOpen && daemon.activeDaemonSessionId === s.id,
      });
    }
    for (const c of conversations) {
      const ts = parseTimestampMs(c.last_message_at || c.updated_at || c.created_at);
      out.push({
        id: c.id,
        kind: "local",
        title: c.title || "Untitled session",
        subtitle: formatRelative(ts),
        timestampMs: ts,
        relativeTime: formatRelative(ts),
        pinned: false,
        archived: c.archived,
        live: false,
        active: !visionDrawerOpen && !daemon.activeDaemonSessionId && activeConversationId === c.id,
      });
    }
    return out
      .filter((item) => {
        if (!normalizedQuery) return true;
        return (
          item.title.toLowerCase().includes(normalizedQuery) ||
          item.subtitle.toLowerCase().includes(normalizedQuery)
        );
      })
      .sort((a, b) => b.timestampMs - a.timestampMs);
  }, [
    daemon.sharedSessions,
    daemon.activeDaemonSessionId,
    conversations,
    activeConversationId,
    visionDrawerOpen,
    normalizedQuery,
  ]);

  const pinnedItems = useMemo(() => allSessions.filter((s) => !s.archived && s.pinned), [allSessions]);
  const todayItems = useMemo(
    () => allSessions.filter((s) => !s.archived && !s.pinned && dateBucket(s.timestampMs) === "today"),
    [allSessions]
  );
  const yesterdayItems = useMemo(
    () =>
      allSessions.filter((s) => !s.archived && !s.pinned && dateBucket(s.timestampMs) === "yesterday"),
    [allSessions]
  );
  const olderItems = useMemo(
    () => allSessions.filter((s) => !s.archived && !s.pinned && dateBucket(s.timestampMs) === "older"),
    [allSessions]
  );
  const archivedItems = useMemo(() => allSessions.filter((s) => s.archived), [allSessions]);

  const handleNewSession = async () => {
    setVisionDrawerOpen(false);
    setWorkspaceMode("chat");
    const cwd = activeProject?.path ?? null;
    if (isTauriRuntime() && daemon.daemonReady) {
      const id = await daemon.attachSession({ workingDir: cwd, autoStart: true });
      if (id) {
        onCloseMobileDrawer?.();
        return;
      }
    }
    const created = await createNewChat({ projectId: activeProjectId });
    if (created) {
      daemon.setActiveDaemonSessionId(null);
      onCloseMobileDrawer?.();
    }
  };

  const handleAttachEngine = async () => {
    if (!isTauriRuntime()) {
      onOpenCommandPalette();
      return;
    }
    setConnecting(true);
    try {
      const id = await daemon.attachSession({
        workingDir: activeProject?.path ?? null,
        autoStart: true,
      });
      await daemon.refreshCliStatus();
      if (id) {
        pushToast({ tone: "success", title: "Connected to Alpha Engine" });
      }
    } catch (err) {
      pushToast({ tone: "error", title: "Could not attach engine", description: String(err) });
    } finally {
      setConnecting(false);
    }
  };

  const handleAddProject = async () => {
    setProjectMenuOpen(false);
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Open inside the desktop app to add folders." });
      return;
    }
    try {
      const selected = await openNativeDialog({ directory: true, multiple: false });
      if (typeof selected === "string" && selected.trim()) {
        const imported = await alphaIpc.importProject(selected);
        await refreshProjects();
        setActiveProjectId(imported.id);
        pushToast({ tone: "success", title: `Added ${imported.name}` });
      }
    } catch (err) {
      pushToast({ tone: "error", title: "Add project failed", description: String(err) });
    }
  };

  const handleSelectSession = async (item: UnifiedSessionItem) => {
    setVisionDrawerOpen(false);
    setWorkspaceMode("chat");
    if (item.kind === "daemon") {
      await daemon.attachSession({ targetSessionId: item.id });
    } else {
      daemon.setActiveDaemonSessionId(null);
      await selectConversation(item.id);
    }
    onCloseMobileDrawer?.();
  };

  const commitRename = async (item: UnifiedSessionItem) => {
    const trimmed = renameDraft.trim();
    setRenamingId(null);
    if (!trimmed) return;
    if (item.kind === "daemon") {
      if (daemon.activeDaemonSessionId !== item.id) {
        await daemon.attachSession({ targetSessionId: item.id });
      }
      await daemon.renameActive(trimmed);
    } else {
      await renameConversation(item.id, trimmed);
    }
  };

  const handleTogglePin = async (item: UnifiedSessionItem) => {
    if (item.kind !== "daemon") return;
    if (daemon.activeDaemonSessionId !== item.id) {
      await daemon.attachSession({ targetSessionId: item.id });
    }
    await daemon.bookmarkActive(!item.pinned);
  };

  const handleArchiveToggle = async (item: UnifiedSessionItem) => {
    if (item.kind === "local") {
      await archiveConversation(item.id, !item.archived);
    }
  };

  const handleDelete = (item: UnifiedSessionItem) => {
    if (item.kind !== "local") return;
    askConfirm({
      title: "Delete session?",
      description: `Permanently delete "${item.title}" and its local history.`,
      confirmLabel: "Delete",
      danger: true,
      onConfirm: async () => {
        await deleteConversation(item.id);
      },
    });
  };

  const profileName = useMemo(() => {
    const home = overview?.alpha_home_path || "";
    const match = home.match(/[/\\](?:Users|home)[/\\]([^/\\]+)/i);
    if (match?.[1]) return match[1];
    return isTauriRuntime() ? "Local Engineer" : "Guest Preview";
  }, [overview?.alpha_home_path]);

  const renderGroup = (label: string, items: UnifiedSessionItem[]) => {
    if (items.length === 0) return null;
    return (
      <section className="mb-4">
        <div className="mb-1 flex items-center justify-between px-2">
          <span className="type-eyebrow">{label}</span>
          <span className="font-mono text-[10px] text-[var(--text-secondary)]">{items.length}</span>
        </div>
        <div className="space-y-0.5">
          {items.map((item) => {
            const isRenaming = renamingId === item.id;
            if (isRenaming) {
              return (
                <div key={item.id} className="px-1">
                  <input
                    autoFocus
                    value={renameDraft}
                    onChange={(e) => setRenameDraft(e.target.value)}
                    onBlur={() => void commitRename(item)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void commitRename(item);
                      if (e.key === "Escape") setRenamingId(null);
                    }}
                    className="swiss-input h-8 w-full px-2 text-[12.5px]"
                  />
                </div>
              );
            }
            return (
              <div
                key={`${item.kind}:${item.id}`}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setContextMenu({ x: e.clientX, y: e.clientY, item });
                }}
                className={cn(
                  "group relative flex items-center justify-between gap-2 border-l-2 px-2.5 py-1.5 transition-colors",
                  item.active
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                    : "border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                <button
                  type="button"
                  onClick={() => void handleSelectSession(item)}
                  className="flex min-w-0 flex-1 flex-col text-left cursor-pointer"
                >
                  <span
                    className={cn(
                      "truncate text-[12.5px] leading-snug",
                      item.active ? "font-semibold text-[var(--text-primary)]" : "font-medium"
                    )}
                  >
                    {item.title}
                  </span>
                  <span className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                    {item.subtitle}
                  </span>
                </button>
                {item.live && (
                  <span
                    title="Active daemon session"
                    className="h-1.5 w-1.5 shrink-0 bg-[var(--accent)]"
                  />
                )}
              </div>
            );
          })}
        </div>
      </section>
    );
  };

  return (
    <aside
      aria-label="Workspace navigation"
      className="swiss-surface flex h-full flex-col overflow-hidden"
    >
      {/* 1. Alpha Logo & Wordmark */}
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3.5">
        <button
          type="button"
          onClick={() => {
            setVisionDrawerOpen(false);
            setWorkspaceMode("chat");
            onCloseMobileDrawer?.();
          }}
          className="flex min-w-0 items-center gap-2 text-left cursor-pointer"
        >
          <AlphaMark size={18} className="shrink-0 text-[var(--text-primary)]" />
          <span className="truncate text-[13px] font-bold tracking-[0.06em] uppercase text-[var(--text-primary)]">
            ALPHA
          </span>
          <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-secondary)]">
            CODE
          </span>
        </button>

        <button
          type="button"
          onClick={() => {
            if (onCloseMobileDrawer) onCloseMobileDrawer();
            else toggleLeftCollapsed();
          }}
          title="Collapse sidebar (Ctrl+B)"
          aria-label="Collapse sidebar"
          className="btn-tertiary btn-icon"
        >
          <PanelLeftClose className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Primary editorial navigation stack in exact required order */}
      <div className="flex flex-col border-b border-[var(--border-subtle)] px-2.5 py-2.5 space-y-1">
        {/* 2. Browser Preview / Engine Status */}
        <button
          type="button"
          onClick={() => void handleAttachEngine()}
          disabled={connecting}
          title={daemon.daemonReady ? "Alpha TUI Engine connected" : "Attach Alpha TUI Engine"}
          className="btn-tertiary h-8 w-full justify-between px-2 text-left"
        >
          <span className="flex min-w-0 items-center gap-2">
            {connecting ? (
              <RefreshCw className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent)]" />
            ) : (
              <Globe
                className={cn(
                  "h-3.5 w-3.5 shrink-0",
                  daemon.daemonReady ? "text-[var(--accent)]" : "text-[var(--text-secondary)]"
                )}
              />
            )}
            <span className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">
              {daemon.daemonReady
                ? "Engine Live"
                : isTauriRuntime()
                  ? "Attach Engine"
                  : "Browser Preview"}
            </span>
          </span>
          <span className="font-mono text-[10px] text-[var(--text-secondary)]">Ctrl K</span>
        </button>

        {/* 3. Alpha Vision — DIRECTLY ABOVE All Workspaces */}
        <button
          type="button"
          data-active={visionDrawerOpen}
          onClick={() => {
            setVisionDrawerOpen(!visionDrawerOpen);
            onCloseMobileDrawer?.();
          }}
          className={cn(
            "flex h-8 w-full items-center justify-between gap-2 border-l-2 px-2 text-left text-[12.5px] transition-colors cursor-pointer",
            visionDrawerOpen
              ? "border-[var(--accent)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
              : "border-transparent font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          )}
        >
          <span className="flex min-w-0 items-center gap-2">
            <AlphaVisionMark size={14} className="shrink-0" />
            <span className="truncate">Alpha Vision</span>
          </span>
          <span className="font-mono text-[10px] uppercase tracking-[0.06em] text-[var(--text-secondary)]">
            {visionDrawerOpen ? "Active" : "OS"}
          </span>
        </button>

        {/* 4. All Workspaces */}
        <div className="relative">
          <button
            type="button"
            onClick={() => setProjectMenuOpen((v) => !v)}
            className="btn-tertiary h-8 w-full justify-between px-2 text-left"
          >
            <span className="flex min-w-0 items-center gap-2">
              <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
              <span className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                {activeProject ? activeProject.name : "All Workspaces"}
              </span>
            </span>
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
          </button>

          {projectMenuOpen && (
            <div className="swiss-popover absolute left-0 right-0 top-[calc(100%+4px)] z-30 max-h-60 overflow-y-auto p-1">
              <button
                type="button"
                onClick={() => {
                  setActiveProjectId(null);
                  setProjectMenuOpen(false);
                }}
                className={cn(
                  "flex w-full items-center px-2.5 py-1.5 text-left text-[12px] cursor-pointer",
                  !activeProjectId
                    ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                    : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                )}
              >
                All Workspaces
              </button>
              {projects
                .filter((p) => !p.archived)
                .map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => {
                      setActiveProjectId(p.id);
                      setProjectMenuOpen(false);
                    }}
                    className={cn(
                      "flex w-full flex-col px-2.5 py-1.5 text-left cursor-pointer",
                      activeProjectId === p.id
                        ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    )}
                  >
                    <span className="truncate text-[12px] font-medium">{p.name}</span>
                    <span className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                      {p.path}
                    </span>
                  </button>
                ))}
              <div className="my-1 border-t border-[var(--border-subtle)]" />
              <button
                type="button"
                onClick={() => void handleAddProject()}
                className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[12px] font-medium text-[var(--accent)] hover:bg-[var(--accent-soft)] cursor-pointer"
              >
                <FolderPlus className="h-3.5 w-3.5" />
                <span>Add Workspace Folder…</span>
              </button>
            </div>
          )}
        </div>

        {/* 5. New Session — Single Primary Action in Sidebar */}
        <div className="pt-1.5">
          <button
            type="button"
            onClick={() => void handleNewSession()}
            className="btn-primary w-full"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Session</span>
          </button>
        </div>

        {/* 6. Search */}
        <div className="relative pt-1">
          <Search className="pointer-events-none absolute left-2.5 top-[13px] h-3.5 w-3.5 text-[var(--text-secondary)]" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search sessions…"
            aria-label="Search sessions"
            className="swiss-input h-8 w-full pl-8 pr-7 text-[12px] placeholder:text-[var(--text-secondary)]"
          />
          {query && (
            <button
              type="button"
              aria-label="Clear search"
              title="Clear search"
              onClick={() => setQuery("")}
              className="absolute right-1.5 top-[9px] p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-3 w-3" />
            </button>
          )}
        </div>
      </div>

      {/* 7. Recent Sessions */}
      <div className="flex-1 overflow-y-auto px-2 py-3">
        {renderGroup("Pinned", pinnedItems)}
        {renderGroup("Today", todayItems)}
        {renderGroup("Yesterday", yesterdayItems)}
        {renderGroup("Older", olderItems)}

        {pinnedItems.length === 0 &&
          todayItems.length === 0 &&
          yesterdayItems.length === 0 &&
          olderItems.length === 0 && (
            <div className="px-2 py-8 text-center font-mono text-[11px] text-[var(--text-secondary)]">
              No recent sessions
            </div>
          )}

        {(agents?.agents ?? []).length > 0 && (
          <section className="mt-3 border-t border-[var(--border-subtle)] pt-3">
            <div className="mb-1 flex items-center justify-between px-2">
              <span className="type-eyebrow">Active Agents</span>
              <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                {agents?.agents.length ?? 0}
              </span>
            </div>
            <div className="space-y-0.5">
              {(agents?.agents ?? []).slice(0, 5).map((a) => (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => {
                    setWorkspaceMode("swarm");
                    onCloseMobileDrawer?.();
                  }}
                  className="flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left text-[12px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <Bot className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                    <span className="truncate">{a.label || a.id.slice(0, 10)}</span>
                  </span>
                  <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                    {a.status}
                  </span>
                </button>
              ))}
            </div>
          </section>
        )}

        {archivedItems.length > 0 && (
          <section className="mt-3 border-t border-[var(--border-subtle)] pt-2">
            <button
              type="button"
              onClick={() => setArchivedOpen((v) => !v)}
              className="flex w-full items-center justify-between px-2 py-1 text-left hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              <span className="flex items-center gap-1.5 type-eyebrow">
                {archivedOpen ? (
                  <ChevronDown className="h-3 w-3" />
                ) : (
                  <ChevronRight className="h-3 w-3" />
                )}
                Archived
              </span>
              <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                {archivedItems.length}
              </span>
            </button>
            {archivedOpen && (
              <div className="mt-1 space-y-0.5">
                {archivedItems.map((item) => (
                  <div
                    key={`arch-${item.id}`}
                    className="flex items-center justify-between gap-2 px-2.5 py-1 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                  >
                    <span className="truncate">{item.title}</span>
                    {item.kind === "local" && (
                      <button
                        type="button"
                        onClick={() => void handleArchiveToggle(item)}
                        className="shrink-0 font-mono text-[10px] text-[var(--accent)] hover:underline cursor-pointer"
                      >
                        Restore
                      </button>
                    )}
                  </div>
                ))}
              </div>
            )}
          </section>
        )}
      </div>

      {/* 8. Settings & User Profile */}
      <div className="shrink-0 border-t border-[var(--border-subtle)] p-2 space-y-0.5">
        <div className="flex items-center justify-between gap-1">
          <button
            type="button"
            onClick={() => openSettings("appearance")}
            className="btn-tertiary h-8 flex-1 justify-start px-2 text-[var(--text-primary)]"
          >
            <Settings className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
            <span>Settings</span>
          </button>
          <button
            type="button"
            onClick={onOpenCommandPalette}
            title="Command Palette (Ctrl+K)"
            aria-label="Open Command Palette"
            className="btn-tertiary btn-icon"
          >
            <Command className="h-3.5 w-3.5" />
          </button>
        </div>

        <button
          type="button"
          onClick={() => openSettings("models")}
          className="flex w-full items-center justify-between gap-2 px-2 py-1.5 text-left hover:bg-[var(--bg-hover)] cursor-pointer"
        >
          <div className="flex min-w-0 items-center gap-2">
            <User className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
            <div className="min-w-0">
              <div className="truncate text-[12px] font-semibold text-[var(--text-primary)]">
                {profileName}
              </div>
              <div className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                {daemon.daemonReady ? "Engine connected" : "Models & CLI"}
              </div>
            </div>
          </div>
          <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
        </button>
      </div>

      {/* Contextual right-click menu */}
      {contextMenu && (
        <div
          style={{ left: contextMenu.x, top: contextMenu.y }}
          className="swiss-popover fixed z-50 w-44 p-1 text-[12px]"
          onClick={(e) => e.stopPropagation()}
        >
          {contextMenu.item.kind === "daemon" && (
            <button
              type="button"
              onClick={() => {
                void handleTogglePin(contextMenu.item);
                setContextMenu(null);
              }}
              className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              <Bookmark className="h-3.5 w-3.5" />
              {contextMenu.item.pinned ? "Unpin session" : "Pin session"}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              setRenamingId(contextMenu.item.id);
              setRenameDraft(contextMenu.item.title);
              setContextMenu(null);
            }}
            className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <Pencil className="h-3.5 w-3.5" />
            Rename
          </button>
          {contextMenu.item.kind === "local" && (
            <>
              <button
                type="button"
                onClick={() => {
                  void handleArchiveToggle(contextMenu.item);
                  setContextMenu(null);
                }}
                className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
              >
                <Archive className="h-3.5 w-3.5" />
                {contextMenu.item.archived ? "Restore" : "Archive"}
              </button>
              <button
                type="button"
                onClick={() => {
                  handleDelete(contextMenu.item);
                  setContextMenu(null);
                }}
                className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[var(--error)] hover:bg-[var(--bg-hover)] cursor-pointer"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete
              </button>
            </>
          )}
        </div>
      )}
    </aside>
  );
}
