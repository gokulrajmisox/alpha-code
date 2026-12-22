import { useEffect, useMemo, useRef, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Archive,
  Bookmark,
  ChevronDown,
  ChevronRight,
  Command,
  Eye,
  FolderCode,
  FolderOpen,
  FolderPlus,
  FolderTree,
  GitBranch,
  GitPullRequest,
  Globe,
  MessageSquare,
  MoreHorizontal,
  PanelLeftClose,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Trash2,
  Users,
  X,
} from "lucide-react";
import { AlphaMark } from "../components/brand/AlphaMark";
import { useAppStore } from "../lib/app-store";
import { useChatModels } from "../lib/chat-model-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";
import { cn } from "../lib/utils";
import { ProjectFileTree } from "./ProjectFileTree";

interface LeftWorkspaceRailProps {
  onOpenCommandPalette: () => void;
  onCloseMobileDrawer?: () => void;
}

type RailSection = "chats" | "files";

interface UnifiedSessionItem {
  id: string;
  kind: "daemon" | "local";
  title: string;
  modelHint: string | null;
  timestampMs: number;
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

const INDICATOR_SPRING = {
  type: "spring" as const,
  stiffness: 520,
  damping: 38,
  mass: 0.7,
};

const QUICK_EASE = [0.22, 1, 0.36, 1] as const;

function parseTimestampMs(raw: string | null | undefined): number {
  if (!raw) return Date.now();
  const parsed = Date.parse(raw);
  return Number.isFinite(parsed) ? parsed : Date.now();
}

interface RailIconButtonProps {
  label: string;
  active?: boolean;
  onClick: () => void;
  children: React.ReactNode;
  reducedMotion: boolean;
  showSharedIndicator?: boolean;
}

function RailIconButton({
  label,
  active = false,
  onClick,
  children,
  reducedMotion,
  showSharedIndicator = true,
}: RailIconButtonProps) {
  const [hovered, setHovered] = useState(false);

  return (
    <div
      className="relative flex items-center justify-center"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onFocus={() => setHovered(true)}
      onBlur={() => setHovered(false)}
    >
      <motion.button
        type="button"
        onClick={onClick}
        aria-label={label}
        aria-current={active ? "page" : undefined}
        whileTap={reducedMotion ? undefined : { scale: 0.92 }}
        transition={{ duration: 0.12, ease: QUICK_EASE }}
        className={cn(
          "relative flex h-9 w-9 items-center justify-center rounded-[var(--radius-sm)] transition-colors duration-150 cursor-pointer",
          active
            ? "text-[var(--accent)]"
            : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        )}
      >
        {active && showSharedIndicator && (
          <>
            <motion.span
              layoutId="rail-active-bg"
              transition={reducedMotion ? { duration: 0 } : INDICATOR_SPRING}
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 rounded-[var(--radius-sm)] bg-[var(--accent-soft)]"
            />
            <motion.span
              layoutId="rail-active-bar"
              transition={reducedMotion ? { duration: 0 } : INDICATOR_SPRING}
              aria-hidden="true"
              className="pointer-events-none absolute left-[-6px] top-1.5 bottom-1.5 w-[2px] bg-[var(--accent)]"
            />
          </>
        )}
        <motion.span
          animate={reducedMotion ? undefined : { scale: hovered ? 1.07 : 1 }}
          transition={{ duration: 0.14, ease: QUICK_EASE }}
          className="relative z-10 flex items-center justify-center"
        >
          {children}
        </motion.span>
      </motion.button>

      {/* Smooth directional tooltip (zero native delay) */}
      <AnimatePresence>
        {hovered && (
          <motion.span
            role="tooltip"
            initial={reducedMotion ? { opacity: 1 } : { opacity: 0, x: -5 }}
            animate={{ opacity: 1, x: 0 }}
            exit={reducedMotion ? { opacity: 0 } : { opacity: 0, x: -3 }}
            transition={{ duration: 0.12, ease: QUICK_EASE }}
            className="pointer-events-none fixed z-[60] ml-2 whitespace-nowrap rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--inverse-surface)] px-2 py-1 font-mono text-[10.5px] font-medium text-[var(--inverse-text)]"
            style={{ left: 48 }}
          >
            {label}
          </motion.span>
        )}
      </AnimatePresence>
    </div>
  );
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
    pushToast,
  } = useAppStore();
  const daemon = useDaemonStore();
  const chatModels = useChatModels();
  const reducedMotion = Boolean(useReducedMotion());
  const {
    workspaceMode,
    toggleLeftCollapsed,
    openSettings,
    setWorkspaceMode,
    setVisionDrawerOpen,
    visionDrawerOpen,
    activePreviewFile,
    openFileInEditor,
  } = useLayout();

  const [railSection, setRailSection] = useState<RailSection>("chats");
  const [query, setQuery] = useState("");
  const [searchFocused, setSearchFocused] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const [projectMenuOpen, setProjectMenuOpen] = useState(false);
  const [archivedOpen, setArchivedOpen] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [connecting, setConnecting] = useState(false);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<UnifiedSessionItem | null>(null);

  // Automatically open Project Files tab when "Search in Files" is triggered from chat.
  useEffect(() => {
    const onSearchFiles = (e: Event) => {
      const q = (e as CustomEvent<string>).detail;
      setRailSection("files");
      if (typeof q === "string" && q.trim()) {
        // Re-emit on next tick after ProjectFileTree mounts if switching tabs.
        window.setTimeout(() => {
          window.dispatchEvent(new CustomEvent("alpha-search-in-files-mount", { detail: q.trim() }));
        }, 40);
      }
    };
    window.addEventListener("alpha-search-in-files", onSearchFiles);
    return () => window.removeEventListener("alpha-search-in-files", onSearchFiles);
  }, []);

  const moreWrapRef = useRef<HTMLDivElement | null>(null);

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

  useEffect(() => {
    if (!moreOpen) return;
    const onDown = (e: MouseEvent) => {
      if (moreWrapRef.current && !moreWrapRef.current.contains(e.target as Node)) {
        setMoreOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMoreOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [moreOpen]);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const normalizedQuery = query.trim().toLowerCase();

  const allSessions = useMemo<UnifiedSessionItem[]>(() => {
    const out: UnifiedSessionItem[] = [];
    for (const s of daemon.sharedSessions) {
      const ts = parseTimestampMs(s.last_active_at || s.updated_at || s.created_at);
      const savedModel = chatModels.getChatModel(`daemon:${s.id}`);
      const modelHint = savedModel?.alpha_swarm ? "Swarm" : savedModel?.model || s.model || null;
      out.push({
        id: s.id,
        kind: "daemon",
        title: s.title || s.short_name || `Session ${s.id.slice(0, 8)}`,
        modelHint,
        timestampMs: ts,
        pinned: s.saved,
        archived: s.archived,
        live: s.is_live,
        active: !visionDrawerOpen && workspaceMode === "chat" && daemon.activeDaemonSessionId === s.id,
      });
    }
    for (const c of conversations) {
      const ts = parseTimestampMs(c.last_message_at || c.updated_at || c.created_at);
      const savedModel = chatModels.getChatModel(`local:${c.id}`);
      const modelHint = savedModel?.alpha_swarm ? "Swarm" : savedModel?.model || c.model_id || null;
      out.push({
        id: c.id,
        kind: "local",
        title: c.title || "Untitled chat",
        modelHint,
        timestampMs: ts,
        pinned: false,
        archived: c.archived,
        live: false,
        active:
          !visionDrawerOpen &&
          workspaceMode === "chat" &&
          !daemon.activeDaemonSessionId &&
          activeConversationId === c.id,
      });
    }
    return out
      .filter((item) => {
        if (!normalizedQuery) return true;
        return (
          item.title.toLowerCase().includes(normalizedQuery) ||
          (item.modelHint || "").toLowerCase().includes(normalizedQuery)
        );
      })
      .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.timestampMs - a.timestampMs);
  }, [
    daemon.sharedSessions,
    daemon.activeDaemonSessionId,
    conversations,
    activeConversationId,
    visionDrawerOpen,
    workspaceMode,
    normalizedQuery,
    chatModels.modelsByChat,
  ]);

  const conversationsList = useMemo(() => allSessions.filter((s) => !s.archived), [allSessions]);
  const archivedChats = useMemo(() => allSessions.filter((s) => s.archived), [allSessions]);

  const handleNewConversation = async () => {
    setVisionDrawerOpen(false);
    setWorkspaceMode("chat");
    const cwd = activeProject?.path ?? null;
    if (isTauriRuntime() && daemon.daemonReady) {
      const id = await daemon.attachSession({ workingDir: cwd, autoStart: true });
      if (id) {
        await alphaIpc.cwEnsureWorkspace(id, "New Conversation", null).catch(() => null);
        onCloseMobileDrawer?.();
        return;
      }
    }
    const created = await createNewChat({ projectId: activeProjectId });
    if (created) {
      await alphaIpc
        .cwEnsureWorkspace(created.id, created.title || "New Conversation", null)
        .catch(() => null);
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
      if (id) pushToast({ tone: "success", title: "Connected to Alpha Engine" });
    } catch (err) {
      pushToast({ tone: "error", title: "Could not attach engine", description: String(err) });
    } finally {
      setConnecting(false);
    }
  };

  const handleAddProject = async () => {
    setProjectMenuOpen(false);
    setMoreOpen(false);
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
        setRailSection("files");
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
    if (isTauriRuntime()) {
      await alphaIpc.cwRenameWorkspace(item.id, trimmed).catch(() => null);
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
    setDeleteTarget(item);
  };

  const confirmDelete = async (deleteFolder: boolean) => {
    const target = deleteTarget;
    setDeleteTarget(null);
    if (!target) return;
    if (isTauriRuntime()) {
      await alphaIpc.cwDeleteWorkspace(target.id, deleteFolder).catch(() => false);
    }
    await deleteConversation(target.id);
  };

  return (
    <aside
      aria-label="Workspace navigation"
      className="flex h-full overflow-hidden border-r border-[var(--border-subtle)] bg-[var(--bg-surface)]"
    >
      {/* LEVEL 1: Fixed Narrow Icon-Only Primary Navigation Rail */}
      <nav
        aria-label="Primary navigation"
        className="flex h-full w-12 shrink-0 flex-col items-center justify-between border-r border-[var(--border-subtle)] bg-[var(--bg-canvas)] py-2.5"
      >
        <div className="flex flex-col items-center gap-1.5">
          {/* Alpha Logo */}
          <motion.button
            type="button"
            whileHover={reducedMotion ? undefined : { scale: 1.06 }}
            whileTap={reducedMotion ? undefined : { scale: 0.92 }}
            transition={{ duration: 0.14, ease: QUICK_EASE }}
            onClick={() => {
              setRailSection("chats");
              setVisionDrawerOpen(false);
              setWorkspaceMode("chat");
            }}
            title="ALPHA CODE"
            aria-label="ALPHA CODE Home"
            className="mb-2 flex h-9 w-9 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-primary)] cursor-pointer"
          >
            <AlphaMark size={20} />
          </motion.button>

          <RailIconButton
            label="Chats"
            active={workspaceMode === "chat" && railSection === "chats" && !visionDrawerOpen}
            reducedMotion={reducedMotion}
            onClick={() => {
              setRailSection("chats");
              setVisionDrawerOpen(false);
              setWorkspaceMode("chat");
            }}
          >
            <MessageSquare className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="Project Files"
            active={railSection === "files" && workspaceMode === "chat" && !visionDrawerOpen}
            reducedMotion={reducedMotion}
            onClick={() => {
              setRailSection("files");
              setVisionDrawerOpen(false);
              setWorkspaceMode("chat");
            }}
          >
            <FolderTree className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>

          <span aria-hidden="true" className="my-1.5 h-px w-6 bg-[var(--border-subtle)]" />

          <RailIconButton
            label="Alpha Swarm"
            active={workspaceMode === "swarm"}
            reducedMotion={reducedMotion}
            onClick={() => {
              setVisionDrawerOpen(false);
              setWorkspaceMode("swarm");
              onCloseMobileDrawer?.();
            }}
          >
            <Users className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="Workflow"
            active={workspaceMode === "workflow"}
            reducedMotion={reducedMotion}
            onClick={() => {
              setVisionDrawerOpen(false);
              setWorkspaceMode("workflow");
              onCloseMobileDrawer?.();
            }}
          >
            <GitBranch className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="Alpha Vision"
            active={visionDrawerOpen}
            reducedMotion={reducedMotion}
            onClick={() => {
              setVisionDrawerOpen(true);
              onCloseMobileDrawer?.();
            }}
          >
            <Eye className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="GitHub & Git"
            active={workspaceMode === "github"}
            reducedMotion={reducedMotion}
            onClick={() => {
              setVisionDrawerOpen(false);
              setWorkspaceMode("github");
              onCloseMobileDrawer?.();
            }}
          >
            <GitPullRequest className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="Project"
            active={workspaceMode === "project"}
            reducedMotion={reducedMotion}
            onClick={() => {
              setVisionDrawerOpen(false);
              setWorkspaceMode("project");
              onCloseMobileDrawer?.();
            }}
          >
            <FolderCode className="h-[17px] w-[17px]" strokeWidth={1.7} />
          </RailIconButton>
        </div>

        {/* Bottom-Aligned Utility Actions */}
        <div className="flex flex-col items-center gap-1.5">
          <span aria-hidden="true" className="my-1 h-px w-6 bg-[var(--border-subtle)]" />

          <RailIconButton
            label="Command Palette (Ctrl+K)"
            reducedMotion={reducedMotion}
            showSharedIndicator={false}
            onClick={onOpenCommandPalette}
          >
            <Command className="h-[16px] w-[16px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="Settings (Ctrl+,)"
            reducedMotion={reducedMotion}
            showSharedIndicator={false}
            onClick={() => openSettings("appearance")}
          >
            <Settings className="h-[16px] w-[16px]" strokeWidth={1.7} />
          </RailIconButton>

          <RailIconButton
            label="Collapse Sidebar (Ctrl+B)"
            reducedMotion={reducedMotion}
            showSharedIndicator={false}
            onClick={() => {
              if (onCloseMobileDrawer) onCloseMobileDrawer();
              else toggleLeftCollapsed();
            }}
          >
            <PanelLeftClose className="h-[16px] w-[16px]" strokeWidth={1.7} />
          </RailIconButton>
        </div>
      </nav>

      {/* LEVEL 2: Independently Scrollable Secondary Sidebar */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-surface)]">
        <AnimatePresence mode="wait" initial={false}>
          {railSection === "chats" ? (
            <motion.div
              key="panel-chats"
              initial={reducedMotion ? false : { opacity: 0, x: -6 }}
              animate={{ opacity: 1, x: 0 }}
              exit={reducedMotion ? undefined : { opacity: 0, x: 6 }}
              transition={{ duration: 0.16, ease: QUICK_EASE }}
              className="flex min-h-0 flex-1 flex-col overflow-hidden"
            >
              {/* Integrated Search Bar + More Options */}
              <div className="flex shrink-0 items-center gap-1.5 px-3 pb-2 pt-3">
                <div
                  className={cn(
                    "flex h-9 min-w-0 flex-1 items-center gap-2 rounded-xl border px-3 transition-colors duration-150",
                    searchFocused
                      ? "border-[var(--accent)] bg-[var(--bg-surface)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]"
                  )}
                >
                  <motion.span
                    animate={reducedMotion ? undefined : { scale: searchFocused ? 1.08 : 1 }}
                    transition={{ duration: 0.14, ease: QUICK_EASE }}
                    className="flex shrink-0 items-center"
                  >
                    <Search
                      className={cn(
                        "h-3.5 w-3.5 transition-colors duration-150",
                        searchFocused ? "text-[var(--accent)]" : "text-[var(--text-secondary)]"
                      )}
                      strokeWidth={1.8}
                    />
                  </motion.span>
                  <input
                    type="text"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    onFocus={() => setSearchFocused(true)}
                    onBlur={() => setSearchFocused(false)}
                    placeholder="Search"
                    aria-label="Search conversations"
                    className="w-full min-w-0 bg-transparent text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
                  />
                  <AnimatePresence>
                    {query && (
                      <motion.button
                        type="button"
                        initial={reducedMotion ? false : { opacity: 0, scale: 0.85 }}
                        animate={{ opacity: 1, scale: 1 }}
                        exit={reducedMotion ? undefined : { opacity: 0, scale: 0.85 }}
                        transition={{ duration: 0.12 }}
                        aria-label="Clear search"
                        onClick={() => setQuery("")}
                        className="flex h-4 w-4 items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        <X className="h-3 w-3" strokeWidth={2} />
                      </motion.button>
                    )}
                  </AnimatePresence>
                </div>

                <div ref={moreWrapRef} className="relative shrink-0">
                  <motion.button
                    type="button"
                    whileTap={reducedMotion ? undefined : { scale: 0.92 }}
                    onClick={() => setMoreOpen((v) => !v)}
                    title="More options"
                    aria-label="More options"
                    aria-expanded={moreOpen}
                    className={cn(
                      "flex h-8 w-8 items-center justify-center rounded-[var(--radius-sm)] transition-colors duration-150 cursor-pointer",
                      moreOpen
                        ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    <MoreHorizontal className="h-4 w-4" strokeWidth={1.7} />
                  </motion.button>

                  <AnimatePresence>
                    {moreOpen && (
                      <motion.div
                        initial={reducedMotion ? false : { opacity: 0, y: -4, scale: 0.98 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={reducedMotion ? undefined : { opacity: 0, y: -3, scale: 0.98 }}
                        transition={{ duration: 0.14, ease: QUICK_EASE }}
                        className="swiss-popover absolute right-0 top-[calc(100%+4px)] z-40 w-48 p-1 text-[12px]"
                      >
                        <button
                          type="button"
                          onClick={() => {
                            setMoreOpen(false);
                            void handleNewConversation();
                          }}
                          className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
                        >
                          <Plus className="h-3.5 w-3.5 text-[var(--text-secondary)]" strokeWidth={1.8} />
                          <span>New conversation</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleAddProject()}
                          className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
                        >
                          <FolderPlus className="h-3.5 w-3.5 text-[var(--text-secondary)]" strokeWidth={1.8} />
                          <span>Open project folder…</span>
                        </button>
                        <button
                          type="button"
                          disabled={connecting}
                          onClick={() => {
                            setMoreOpen(false);
                            void handleAttachEngine();
                          }}
                          className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer disabled:opacity-50"
                        >
                          {connecting ? (
                            <RefreshCw className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
                          ) : (
                            <Globe className="h-3.5 w-3.5 text-[var(--text-secondary)]" strokeWidth={1.8} />
                          )}
                          <span>{daemon.daemonReady ? "Engine connected" : "Attach engine"}</span>
                        </button>
                        <div className="my-1 border-t border-[var(--border-subtle)]" />
                        <button
                          type="button"
                          onClick={() => {
                            setMoreOpen(false);
                            openSettings("models");
                          }}
                          className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
                        >
                          <Settings className="h-3.5 w-3.5 text-[var(--text-secondary)]" strokeWidth={1.8} />
                          <span>Models & settings</span>
                        </button>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
              </div>

              {/* Scrollable Conversations List */}
              <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-3 pt-1">
                {/* Single Primary Action: New Conversation */}
                <motion.button
                  type="button"
                  whileTap={reducedMotion ? undefined : { scale: 0.985 }}
                  transition={{ duration: 0.12 }}
                  onClick={() => void handleNewConversation()}
                  className="mb-3 flex w-full items-center justify-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-[12.5px] font-semibold text-[var(--text-primary)] shadow-[0_1px_2px_rgba(17,17,17,0.03)] transition-all duration-150 hover:border-[var(--accent)] hover:bg-[var(--accent-soft)] hover:text-[var(--accent)] cursor-pointer"
                >
                  <Plus className="h-3.5 w-3.5 shrink-0" strokeWidth={2} />
                  <span>New conversation</span>
                </motion.button>

                {/* Conversations Header */}
                <div className="mb-1 px-2.5">
                  <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.08em] text-[var(--text-secondary)]">
                    Conversations
                  </span>
                </div>

                {/* Clean Borderless Vertical Conversation List */}
                {conversationsList.length === 0 ? (
                  <div className="px-2.5 py-3 text-[12px] text-[var(--text-secondary)]">
                    {normalizedQuery ? "No matching conversations." : "No conversations yet."}
                  </div>
                ) : (
                  <div className="space-y-0.5">
                    <AnimatePresence initial={false}>
                      {conversationsList.map((item, idx) => {
                        if (renamingId === item.id) {
                          return (
                            <div key={item.id} className="px-1.5 py-0.5">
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
                          <motion.button
                            key={`${item.kind}:${item.id}`}
                            type="button"
                            initial={reducedMotion ? false : { opacity: 0, y: 4 }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={reducedMotion ? undefined : { opacity: 0, x: -6 }}
                            transition={{
                              duration: 0.16,
                              delay: reducedMotion ? 0 : Math.min(idx * 0.025, 0.14),
                              ease: QUICK_EASE,
                            }}
                            whileTap={reducedMotion ? undefined : { scale: 0.985 }}
                            onClick={() => void handleSelectSession(item)}
                            onContextMenu={(e) => {
                              e.preventDefault();
                              setContextMenu({ x: e.clientX, y: e.clientY, item });
                            }}
                            className={cn(
                              "group relative flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2 text-left transition-colors duration-150 cursor-pointer",
                              item.active
                                ? "text-[var(--text-primary)]"
                                : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            )}
                          >
                            {item.active && (
                              <motion.span
                                layoutId="chat-active-bg"
                                transition={reducedMotion ? { duration: 0 } : INDICATOR_SPRING}
                                aria-hidden="true"
                                className="pointer-events-none absolute inset-0 rounded-xl bg-[var(--accent-soft)]"
                              />
                            )}
                            <span
                              className={cn(
                                "relative z-10 truncate text-[12.5px] leading-snug",
                                item.active ? "font-semibold text-[var(--text-primary)]" : "font-normal"
                              )}
                            >
                              {item.title}
                            </span>
                            <span className="relative z-10 flex shrink-0 items-center gap-1.5">
                              {item.live && (
                                <span
                                  title="Active session"
                                  className="h-1.5 w-1.5 bg-[var(--accent)]"
                                />
                              )}
                              {item.modelHint && (
                                <span className="hidden max-w-[64px] truncate font-mono text-[9.5px] text-[var(--text-secondary)] group-hover:inline">
                                  {item.modelHint}
                                </span>
                              )}
                            </span>
                          </motion.button>
                        );
                      })}
                    </AnimatePresence>
                  </div>
                )}

                {/* Archived (only visible when non-empty) */}
                {archivedChats.length > 0 && (
                  <div className="mt-4 border-t border-[var(--border-subtle)] pt-2">
                    <button
                      type="button"
                      onClick={() => setArchivedOpen((v) => !v)}
                      className="flex w-full items-center justify-between px-2.5 py-1 text-left text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <span className="flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-[0.08em]">
                        {archivedOpen ? (
                          <ChevronDown className="h-3 w-3" />
                        ) : (
                          <ChevronRight className="h-3 w-3" />
                        )}
                        Archived
                      </span>
                      <span className="font-mono text-[10px]">{archivedChats.length}</span>
                    </button>
                    <AnimatePresence initial={false}>
                      {archivedOpen && (
                        <motion.div
                          initial={reducedMotion ? false : { opacity: 0, height: 0 }}
                          animate={{ opacity: 1, height: "auto" }}
                          exit={reducedMotion ? undefined : { opacity: 0, height: 0 }}
                          transition={{ duration: 0.16, ease: QUICK_EASE }}
                          className="overflow-hidden"
                        >
                          <div className="mt-1 space-y-0.5">
                            {archivedChats.map((item) => (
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
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </div>
                )}
              </div>
            </motion.div>
          ) : (
            /* Project Files Secondary Sidebar */
            <motion.div
              key="panel-files"
              initial={reducedMotion ? false : { opacity: 0, x: 6 }}
              animate={{ opacity: 1, x: 0 }}
              exit={reducedMotion ? undefined : { opacity: 0, x: -6 }}
              transition={{ duration: 0.16, ease: QUICK_EASE }}
              className="flex min-h-0 flex-1 flex-col"
            >
              <div className="relative shrink-0 border-b border-[var(--border-subtle)] px-2.5 py-2.5">
                <motion.button
                  type="button"
                  whileTap={reducedMotion ? undefined : { scale: 0.985 }}
                  onClick={() => setProjectMenuOpen((v) => !v)}
                  className="flex h-8 w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2 text-left transition-colors duration-150 hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" strokeWidth={1.8} />
                    <span className="truncate text-[12.5px] font-semibold text-[var(--text-primary)]">
                      {activeProject ? activeProject.name : "Select project"}
                    </span>
                  </span>
                  <motion.span
                    animate={reducedMotion ? undefined : { rotate: projectMenuOpen ? 180 : 0 }}
                    transition={{ duration: 0.15, ease: QUICK_EASE }}
                    className="flex shrink-0 items-center"
                  >
                    <ChevronDown className="h-3.5 w-3.5 text-[var(--text-secondary)]" strokeWidth={1.8} />
                  </motion.span>
                </motion.button>

                <AnimatePresence>
                  {projectMenuOpen && (
                    <motion.div
                      initial={reducedMotion ? false : { opacity: 0, y: -4, scale: 0.98 }}
                      animate={{ opacity: 1, y: 0, scale: 1 }}
                      exit={reducedMotion ? undefined : { opacity: 0, y: -3, scale: 0.98 }}
                      transition={{ duration: 0.14, ease: QUICK_EASE }}
                      className="swiss-popover absolute left-2.5 right-2.5 top-[calc(100%-2px)] z-30 max-h-60 overflow-y-auto p-1"
                    >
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
                              "flex w-full flex-col rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left transition-colors cursor-pointer",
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
                        className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12px] font-medium text-[var(--accent)] transition-colors hover:bg-[var(--accent-soft)] cursor-pointer"
                      >
                        <FolderPlus className="h-3.5 w-3.5" strokeWidth={1.8} />
                        <span>Add Workspace Folder…</span>
                      </button>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>

              <ProjectFileTree
                projectId={activeProjectId}
                projectName={activeProject?.name ?? null}
                activeFile={activePreviewFile}
                onSelectFile={(relPath) => {
                  openFileInEditor(relPath);
                  onCloseMobileDrawer?.();
                }}
              />
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      {/* Contextual right-click menu */}
      <AnimatePresence>
        {contextMenu && (
          <motion.div
            initial={reducedMotion ? false : { opacity: 0, scale: 0.96 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={reducedMotion ? undefined : { opacity: 0, scale: 0.96 }}
            transition={{ duration: 0.12, ease: QUICK_EASE }}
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
                className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
              >
                <Bookmark className="h-3.5 w-3.5" strokeWidth={1.8} />
                {contextMenu.item.pinned ? "Unpin chat" : "Pin chat"}
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setRenamingId(contextMenu.item.id);
                setRenameDraft(contextMenu.item.title);
                setContextMenu(null);
              }}
              className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              <Pencil className="h-3.5 w-3.5" strokeWidth={1.8} />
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
                  className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <Archive className="h-3.5 w-3.5" strokeWidth={1.8} />
                  {contextMenu.item.archived ? "Restore" : "Archive"}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    handleDelete(contextMenu.item);
                    setContextMenu(null);
                  }}
                  className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[var(--error)] transition-colors hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <Trash2 className="h-3.5 w-3.5" strokeWidth={1.8} />
                  Delete
                </button>
              </>
            )}
          </motion.div>
        )}
      </AnimatePresence>

      {/* Explicit Conversation Delete Dialog (chat-only vs chat+isolated folder) */}
      <AnimatePresence>
        {deleteTarget && (
          <motion.div
            initial={reducedMotion ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reducedMotion ? undefined : { opacity: 0 }}
            transition={{ duration: 0.12 }}
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) setDeleteTarget(null);
            }}
            className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
          >
            <motion.div
              initial={reducedMotion ? false : { opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={reducedMotion ? undefined : { opacity: 0, scale: 0.97 }}
              transition={{ duration: 0.14 }}
              className="w-full max-w-md border border-[var(--border-strong)] bg-[var(--bg-surface)] p-5 shadow-xl"
            >
              <div className="text-[15px] font-semibold text-[var(--text-primary)]">
                Delete &ldquo;{deleteTarget.title}&rdquo;?
              </div>
              <p className="mt-1.5 text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                Choose whether to remove only the conversation record or also delete its isolated folder under <code>Alpha Projects/</code>. Linked external project repositories are never deleted.
              </p>
              <div className="mt-4 flex flex-col gap-2 sm:flex-row sm:justify-end">
                <button
                  type="button"
                  onClick={() => setDeleteTarget(null)}
                  className="btn-tertiary btn-sm"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={() => void confirmDelete(false)}
                  className="btn-secondary btn-sm"
                >
                  Delete chat only
                </button>
                <button
                  type="button"
                  onClick={() => void confirmDelete(true)}
                  className="inline-flex h-8 items-center justify-center bg-[var(--error)] px-3 text-[12px] font-semibold text-white hover:opacity-90 cursor-pointer"
                >
                  Delete chat &amp; folder
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </aside>
  );
}
