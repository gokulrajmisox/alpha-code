import React, { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Activity,
  Bell,
  Bot,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Database,
  Eye,
  FolderGit2,
  FolderPlus,
  Home,
  Layers,
  Monitor,
  Moon,
  PanelLeft,
  PanelRight,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Sun,
  WifiOff,
  X,
} from "lucide-react";
import { AlphaWordmark } from "../brand/AlphaMark";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { useTheme } from "../../lib/theme";
import type { AppRoute, ThemeMode } from "../../lib/types";
import { cn, formatRelativeTime } from "../../lib/utils";
import { Kbd, StatusBadge } from "../ui";

const NAV_ITEMS: {
  id: AppRoute;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  shortcut: string;
}[] = [
  { id: "home", label: "Home", icon: Home, shortcut: "H" },
  { id: "projects", label: "Projects", icon: FolderGit2, shortcut: "P" },
  { id: "product", label: "Product", icon: Layers, shortcut: "O" },
  { id: "agents", label: "Agents", icon: Bot, shortcut: "A" },
  { id: "vision", label: "Vision", icon: Eye, shortcut: "V" },
  { id: "memory", label: "Memory", icon: Database, shortcut: "M" },
  { id: "activity", label: "Activity", icon: Activity, shortcut: "L" },
  { id: "settings", label: "Settings", icon: Settings, shortcut: "S" },
];

const EASE = [0.22, 1, 0.36, 1] as const;
const SIDEBAR_KEY = "alpha-desktop-sidebar-collapsed";
const INSPECTOR_KEY = "alpha-desktop-inspector-open";

function readBoolPref(key: string, fallback: boolean): boolean {
  try {
    const raw = window.localStorage.getItem(key);
    if (raw === "1") return true;
    if (raw === "0") return false;
  } catch {
    // ignore
  }
  return fallback;
}

function CopyMetaButton({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // ignore clipboard restrictions
    }
  };
  return (
    <button
      type="button"
      onClick={() => void copy()}
      aria-label={`Copy ${label}`}
      title={copied ? "Copied" : `Copy ${label}`}
      className="shrink-0 rounded p-0.5 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
    >
      {copied ? (
        <Check className="h-3 w-3 text-[var(--success)]" aria-hidden="true" />
      ) : (
        <Copy className="h-3 w-3" aria-hidden="true" />
      )}
    </button>
  );
}

function InspectorSection({
  title,
  count,
  defaultOpen = true,
  children,
}: {
  title: string;
  count?: number;
  defaultOpen?: boolean;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const reduced = useReducedMotion();
  return (
    <section className="border-b border-[var(--border-subtle)] py-3.5 first:pt-0">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="flex w-full items-center justify-between gap-2 text-left text-[12px] font-medium text-[var(--text-primary)] cursor-pointer"
      >
        <span className="flex items-center gap-1.5">
          {open ? (
            <ChevronDown className="h-3 w-3 text-[var(--text-tertiary)]" aria-hidden="true" />
          ) : (
            <ChevronRight className="h-3 w-3 text-[var(--text-tertiary)]" aria-hidden="true" />
          )}
          <span>{title}</span>
        </span>
        {count != null && (
          <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{count}</span>
        )}
      </button>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            initial={reduced ? false : { height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={reduced ? undefined : { height: 0, opacity: 0 }}
            transition={{ duration: 0.16, ease: EASE }}
            className="overflow-hidden"
          >
            <div className="pt-2.5">{children}</div>
          </motion.div>
        )}
      </AnimatePresence>
    </section>
  );
}

export function AppShell({ children }: { children: React.ReactNode }) {
  const {
    route,
    setRoute,
    activeProjectId,
    openProject,
    selectedAgentId,
    projects,
    overview,
    agents,
    vision,
    activity,
    readActivityIds,
    markActivityRead,
    markAllActivityRead,
    clearAllActivity,
    settings,
    refreshing,
    refreshAll,
    refreshSettings,
    openSettingsSection,
    requestProjectsModal,
    setCommandPaletteOpen,
    setOnboardingOpen,
    pushToast,
  } = useAppStore();
  const { mode: themeMode, resolved, setMode } = useTheme();
  const reduced = useReducedMotion();

  const [collapsed, setCollapsed] = useState<boolean>(() => readBoolPref(SIDEBAR_KEY, false));
  const [inspectorOpen, setInspectorOpen] = useState<boolean>(() => readBoolPref(INSPECTOR_KEY, false));
  const [openMenu, setOpenMenu] = useState<null | "notif" | "conn" | "provider" | "theme" | "workspace">(null);

  const toggleCollapsed = () => {
    setCollapsed((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(SIDEBAR_KEY, next ? "1" : "0");
      } catch {
        // ignore
      }
      return next;
    });
  };

  const toggleInspector = () => {
    setInspectorOpen((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(INSPECTOR_KEY, next ? "1" : "0");
      } catch {
        // ignore
      }
      return next;
    });
  };

  const activeProject = projects.find((p) => p.id === activeProjectId) ?? null;
  const activeAgents = agents?.agents ?? [];
  const selectedAgent = activeAgents.find((a) => a.id === selectedAgentId) ?? activeAgents[0] ?? null;
  const workingAgents = activeAgents.filter((a) => a.status === "working").length;
  const waitingApproval =
    Boolean(vision?.pending_approval) ||
    activeAgents.some((a) => a.status === "waiting_approval");
  const unreadCount = activity.filter((ev) => !readActivityIds.has(ev.id)).length;

  useEffect(() => {
    let awaitingGo = false;
    let goTimer: number | null = null;

    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inEditable =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT" ||
        target?.isContentEditable;

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpenMenu(null);
        setCommandPaletteOpen(true);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        toggleCollapsed();
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "i") {
        e.preventDefault();
        toggleInspector();
        return;
      }
      if (e.key === "Escape") {
        setOpenMenu(null);
        return;
      }
      if (inEditable) return;

      if (e.key.toLowerCase() === "g" && !e.metaKey && !e.ctrlKey && !e.altKey) {
        awaitingGo = true;
        if (goTimer) window.clearTimeout(goTimer);
        goTimer = window.setTimeout(() => {
          awaitingGo = false;
        }, 900);
        return;
      }

      if (awaitingGo) {
        awaitingGo = false;
        if (goTimer) window.clearTimeout(goTimer);
        const map: Record<string, AppRoute> = {
          h: "home",
          p: "projects",
          o: "product",
          w: "workspace",
          a: "agents",
          v: "vision",
          m: "memory",
          l: "activity",
          s: "settings",
        };
        const dest = map[e.key.toLowerCase()];
        if (dest) {
          e.preventDefault();
          setOpenMenu(null);
          setRoute(dest);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      if (goTimer) window.clearTimeout(goTimer);
    };
  }, [setCommandPaletteOpen, setRoute]);

  const activeNavRoute: AppRoute = route === "workspace" ? "projects" : route;
  const recentNotifs = activity.slice(0, 8);
  const isMac = /Mac|iPhone|iPad/i.test(navigator.platform);
  const activeWorkspaces = projects.filter((p) => !p.archived);
  const providers = settings?.providers ?? [];

  const handleSelectTheme = (next: ThemeMode) => {
    setMode(next);
    setOpenMenu(null);
    if (isTauriRuntime()) {
      void alphaIpc
        .saveSettings({ theme: next })
        .then(() => refreshSettings())
        .catch(() => {});
    }
  };

  const handleRetryConnection = async () => {
    await refreshAll();
    pushToast({
      title: isTauriRuntime() ? "Runtime status refreshed" : "Desktop bridge still offline",
      description: isTauriRuntime()
        ? undefined
        : "Launch inside the Tauri desktop app to connect to your local Rust backend.",
      tone: isTauriRuntime() ? "success" : "warning",
    });
  };

  const handleSelectDefaultModel = async (providerId: string, model: string) => {
    try {
      await alphaIpc.saveSettings({ default_provider: providerId, default_model: model });
      await refreshSettings();
      setOpenMenu(null);
      pushToast({ title: `Default model set to ${model}`, tone: "success" });
    } catch (err) {
      pushToast({ title: "Cannot update model offline", description: String(err), tone: "warning" });
    }
  };

  return (
    <div className="flex h-full w-full overflow-hidden bg-[var(--bg-app)] text-[var(--text-body)]">
      {/* Compact Architectural Sidebar */}
      <motion.aside
        aria-label="Primary navigation"
        initial={false}
        animate={{ width: collapsed ? 56 : 216 }}
        transition={reduced ? { duration: 0 } : { duration: 0.2, ease: EASE }}
        className="relative flex shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg-sidebar)]"
      >
        <div
          className={cn(
            "flex h-[var(--topbar-height)] shrink-0 items-center px-3 overflow-hidden",
            collapsed ? "justify-center" : "justify-between"
          )}
        >
          <button
            type="button"
            onClick={() => {
              setOpenMenu(null);
              setRoute("home");
            }}
            className="flex items-center rounded-[var(--radius-xs)] py-1 hover:opacity-80 transition-opacity cursor-pointer"
            aria-label="ALPHA CODE Home"
            title="Home (G then H)"
          >
            <AlphaWordmark collapsed={collapsed} />
          </button>
          {!collapsed && (
            <button
              type="button"
              onClick={toggleCollapsed}
              aria-label="Collapse sidebar"
              title={`Collapse sidebar (${isMac ? "⌘" : "Ctrl"}+B)`}
              className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
            >
              <PanelLeft className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </div>

        <nav className="flex-1 space-y-0.5 overflow-y-auto px-2 pt-3 pb-2">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = activeNavRoute === item.id;
            const showDot =
              (item.id === "agents" && workingAgents > 0) ||
              (item.id === "vision" && Boolean(vision?.mic_streaming || vision?.pending_approval));
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => {
                  setOpenMenu(null);
                  setRoute(item.id);
                }}
                aria-current={active ? "page" : undefined}
                title={collapsed ? `${item.label} (G ${item.shortcut})` : `${item.label} (G then ${item.shortcut})`}
                className={cn(
                  "group relative flex h-8 w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 text-[13px] tracking-[-0.01em] transition-colors cursor-pointer active:scale-[0.985]",
                  collapsed && "justify-center px-0",
                  active
                    ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                    : "font-normal text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                {active && (
                  <motion.span
                    layoutId="alpha-nav-rail"
                    transition={reduced ? { duration: 0 } : { duration: 0.22, ease: EASE }}
                    aria-hidden="true"
                    className="absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full bg-[var(--accent)]"
                  />
                )}
                <Icon
                  className={cn(
                    "h-[15px] w-[15px] shrink-0 transition-colors",
                    active
                      ? "text-[var(--accent)]"
                      : "text-[var(--text-tertiary)] group-hover:text-[var(--text-secondary)]"
                  )}
                  aria-hidden="true"
                />
                {!collapsed && <span className="truncate flex-1 text-left">{item.label}</span>}
                {!collapsed && item.id === "agents" && workingAgents > 0 && (
                  <span className="font-mono text-[10.5px] text-[var(--text-secondary)]">
                    {workingAgents}
                  </span>
                )}
                {!collapsed && item.id === "vision" && vision?.mic_streaming && (
                  <span className="h-1.5 w-1.5 rounded-full bg-[var(--error)]" title="Microphone live" />
                )}
                {collapsed && showDot && (
                  <span
                    aria-hidden="true"
                    className={cn(
                      "absolute right-2 top-1.5 h-1.5 w-1.5 rounded-full",
                      vision?.pending_approval || vision?.mic_streaming
                        ? "bg-[var(--error)]"
                        : "bg-[var(--accent)]"
                    )}
                  />
                )}
              </button>
            );
          })}
        </nav>

        {/* Bottom Workspace Selector Popover */}
        <div className="relative shrink-0 border-t border-[var(--border-subtle)] p-2">
          {!collapsed ? (
            <button
              type="button"
              onClick={() => setOpenMenu((m) => (m === "workspace" ? null : "workspace"))}
              aria-expanded={openMenu === "workspace"}
              aria-label="Switch or manage workspace"
              className="group flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left hover:bg-[var(--bg-hover)] transition-colors cursor-pointer"
            >
              <span
                aria-hidden="true"
                className={cn(
                  "h-1.5 w-1.5 shrink-0 rounded-full",
                  overview?.connection === "connected"
                    ? "bg-[var(--success)]"
                    : overview?.connection === "degraded"
                      ? "bg-[var(--warning)]"
                      : "bg-[var(--text-tertiary)]"
                )}
              />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[12px] font-medium text-[var(--text-primary)]">
                  {activeProject ? activeProject.name : "No workspace"}
                </span>
                <span className="block truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                  {activeProject?.branch
                    ? activeProject.branch
                    : overview?.daemon_alive
                      ? "daemon connected"
                      : overview?.alpha_binary_path
                        ? "binary ready"
                        : overview?.vision_reachable
                          ? "vision only"
                          : "offline"}
                </span>
              </span>
              <ChevronRight className="h-3 w-3 text-[var(--text-tertiary)] group-hover:text-[var(--text-primary)] transition-colors" aria-hidden="true" />
            </button>
          ) : (
            <button
              type="button"
              onClick={toggleCollapsed}
              aria-label="Expand sidebar"
              title={`Expand sidebar (${isMac ? "⌘" : "Ctrl"}+B)`}
              className="flex h-8 w-full items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <PanelLeft className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}

          {openMenu === "workspace" && !collapsed && (
            <>
              <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
              <div
                role="menu"
                aria-label="Workspace selector"
                className="absolute bottom-[calc(100%+6px)] left-2 z-40 w-60 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-2"
                style={{ boxShadow: "var(--shadow-lg)" }}
              >
                <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-2 pb-1.5 mb-1.5">
                  <span className="type-eyebrow">Workspaces</span>
                  <span className="font-mono text-[10px] text-[var(--text-tertiary)]">
                    {overview?.connection ?? "offline"}
                  </span>
                </div>
                {activeWorkspaces.length === 0 ? (
                  <p className="px-2 py-2.5 text-[12px] text-[var(--text-tertiary)]">
                    No workspaces added yet.
                  </p>
                ) : (
                  <ul className="max-h-44 space-y-0.5 overflow-y-auto mb-1.5">
                    {activeWorkspaces.map((p) => (
                      <li key={p.id}>
                        <button
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setOpenMenu(null);
                            openProject(p.id);
                          }}
                          className={cn(
                            "flex w-full items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer",
                            p.id === activeProjectId ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]" : "text-[var(--text-secondary)]"
                          )}
                        >
                          <span className="truncate">{p.name}</span>
                          {p.branch && <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">{p.branch}</span>}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <div className="border-t border-[var(--border-subtle)] pt-1.5 space-y-0.5">
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setOpenMenu(null);
                      requestProjectsModal("create");
                    }}
                    className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <Plus className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />
                    Create workspace
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setOpenMenu(null);
                      requestProjectsModal("import");
                    }}
                    className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
                    Import repository
                  </button>
                </div>
              </div>
            </>
          )}
        </div>
      </motion.aside>

      {/* Main Column */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* Ultra-minimal 48px Header */}
        <header className="flex h-[var(--topbar-height)] shrink-0 items-center justify-between gap-4 border-b border-[var(--border-subtle)] bg-[var(--bg-app)] px-5">
          <div className="flex min-w-0 items-center gap-3">
            <span className="truncate text-[12.5px] text-[var(--text-secondary)]">
              {route === "workspace" && activeProject ? (
                <span className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setRoute("projects")}
                    className="hover:text-[var(--text-primary)] transition-colors cursor-pointer"
                  >
                    Projects
                  </button>
                  <span aria-hidden="true" className="text-[var(--text-tertiary)]">/</span>
                  <span className="font-medium text-[var(--text-primary)]">{activeProject.name}</span>
                </span>
              ) : (
                <span className="capitalize font-medium text-[var(--text-primary)]">{route}</span>
              )}
            </span>

            {waitingApproval && (
              <button type="button" onClick={() => setRoute("vision")} className="cursor-pointer">
                <StatusBadge tone="warning">Approval pending</StatusBadge>
              </button>
            )}

            {/* Clickable Connection Diagnostics Trigger */}
            {overview?.connection !== "connected" && (
              <div className="relative">
                <button
                  type="button"
                  onClick={() => setOpenMenu((m) => (m === "conn" ? null : "conn"))}
                  aria-expanded={openMenu === "conn"}
                  aria-label="Connection diagnostics"
                  className="inline-flex items-center gap-1.5 rounded-[var(--radius-xs)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
                >
                  <WifiOff className="h-3 w-3" aria-hidden="true" />
                  <span>{overview?.connection === "degraded" ? "Degraded" : "Offline"}</span>
                </button>

                {openMenu === "conn" && (
                  <>
                    <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
                    <div
                      role="dialog"
                      aria-label="Connection diagnostics"
                      className="absolute left-0 top-8 z-40 w-80 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-4"
                      style={{ boxShadow: "var(--shadow-lg)" }}
                    >
                      <div className="mb-2.5 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                        <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
                          Connection diagnostics
                        </span>
                        <StatusBadge tone="neutral">Offline</StatusBadge>
                      </div>
                      <dl className="space-y-1.5 text-[11.5px]">
                        <div className="flex justify-between gap-2">
                          <dt className="text-[var(--text-secondary)]">Bridge</dt>
                          <dd className="font-mono text-[var(--text-primary)]">
                            {isTauriRuntime() ? "tauri" : "browser preview"}
                          </dd>
                        </div>
                        <div className="flex justify-between gap-2">
                          <dt className="text-[var(--text-secondary)]">Alpha home</dt>
                          <dd className="truncate font-mono text-[var(--text-primary)]">
                            {overview?.alpha_home_path ?? "~/.alpha"}
                          </dd>
                        </div>
                        <div className="flex justify-between gap-2">
                          <dt className="text-[var(--text-secondary)]">Vision bind</dt>
                          <dd className="font-mono text-[var(--text-primary)]">
                            {overview?.vision_bind ?? "127.0.0.1:8791"}
                          </dd>
                        </div>
                      </dl>
                      {(overview?.notes ?? []).length > 0 && (
                        <p className="mt-2.5 border-t border-[var(--border-subtle)] pt-2 text-[11.5px] leading-[1.45] text-[var(--text-secondary)]">
                          {overview?.notes[0]}
                        </p>
                      )}
                      <div className="mt-3 flex justify-end gap-2">
                        <button
                          type="button"
                          onClick={() => {
                            setOpenMenu(null);
                            openSettingsSection("advanced");
                          }}
                          className="h-7 rounded-[var(--radius-sm)] px-2.5 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                        >
                          CLI guide
                        </button>
                        <button
                          type="button"
                          disabled={refreshing}
                          onClick={() => void handleRetryConnection()}
                          className="inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] bg-[var(--accent)] px-2.5 text-[11.5px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:opacity-60 cursor-pointer"
                        >
                          <RefreshCw className={cn("h-3 w-3", refreshing && "animate-spin")} aria-hidden="true" />
                          Retry
                        </button>
                      </div>
                    </div>
                  </>
                )}
              </div>
            )}
          </div>

          {/* Center Command Trigger */}
          <button
            type="button"
            onClick={() => {
              setOpenMenu(null);
              setCommandPaletteOpen(true);
            }}
            className="hidden md:flex h-7 w-full max-w-[300px] items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12px] text-[var(--text-tertiary)] hover:border-[var(--border)] hover:text-[var(--text-secondary)] transition-colors cursor-pointer"
            aria-label="Open command search"
          >
            <span className="flex items-center gap-2 truncate">
              <Search className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span>Jump or search…</span>
            </span>
            <span className="flex items-center gap-0.5 shrink-0">
              <Kbd>{isMac ? "⌘" : "Ctrl"}</Kbd>
              <Kbd>K</Kbd>
            </span>
          </button>

          {/* Right Controls */}
          <div className="flex items-center gap-1 shrink-0">
            {/* Provider Selector Popover */}
            <div className="relative hidden lg:block">
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === "provider" ? null : "provider"))}
                aria-expanded={openMenu === "provider"}
                aria-label="Models and providers"
                className="inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              >
                <span
                  aria-hidden="true"
                  className={cn(
                    "h-[5px] w-[5px] rounded-full",
                    (overview?.configured_providers_count ?? 0) > 0
                      ? "bg-[var(--success)]"
                      : "bg-[var(--text-tertiary)]"
                  )}
                />
                <span>
                  {(overview?.configured_providers_count ?? 0) > 0
                    ? `${overview?.configured_providers_count} ready`
                    : "no provider"}
                </span>
              </button>

              {openMenu === "provider" && (
                <>
                  <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
                  <div
                    role="dialog"
                    aria-label="Provider availability"
                    className="absolute right-0 top-9 z-40 w-72 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-3"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    <div className="mb-2 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                      <span className="text-[12px] font-medium text-[var(--text-primary)]">Providers</span>
                      <button
                        type="button"
                        onClick={() => {
                          setOpenMenu(null);
                          openSettingsSection("providers");
                        }}
                        className="text-[11.5px] text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                      >
                        Manage
                      </button>
                    </div>
                    {providers.length === 0 ? (
                      <p className="py-3 text-[12px] text-[var(--text-tertiary)]">
                        Connect through the Tauri desktop shell to detect configured API keys and local models.
                      </p>
                    ) : (
                      <ul className="space-y-0.5">
                        {providers.map((p) => {
                          const available = p.configured || p.local;
                          return (
                            <li key={p.id}>
                              <button
                                type="button"
                                disabled={!available}
                                onClick={() => void handleSelectDefaultModel(p.id, p.default_model)}
                                className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] disabled:opacity-45 disabled:cursor-not-allowed cursor-pointer"
                              >
                                <span className="min-w-0">
                                  <span className="block truncate text-[var(--text-primary)]">{p.name}</span>
                                  <span className="block truncate font-mono text-[10px] text-[var(--text-tertiary)]">
                                    {p.default_model}
                                  </span>
                                </span>
                                <span className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)]">
                                  {p.configured ? "ready" : p.local ? "local" : "missing"}
                                </span>
                              </button>
                            </li>
                          );
                        })}
                      </ul>
                    )}
                  </div>
                </>
              )}
            </div>

            {/* Theme Switcher Popover (Dark / Light / System) */}
            <div className="relative">
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === "theme" ? null : "theme"))}
                aria-label="Theme preference"
                aria-expanded={openMenu === "theme"}
                title={`Theme: ${themeMode}`}
                className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              >
                {resolved === "dark" ? (
                  <Sun className="h-3.5 w-3.5" aria-hidden="true" />
                ) : (
                  <Moon className="h-3.5 w-3.5" aria-hidden="true" />
                )}
              </button>

              {openMenu === "theme" && (
                <>
                  <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
                  <div
                    role="menu"
                    aria-label="Select theme"
                    className="absolute right-0 top-9 z-40 w-36 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-1"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    {(
                      [
                        { id: "dark", label: "Dark", icon: Moon },
                        { id: "light", label: "Light", icon: Sun },
                        { id: "system", label: "System", icon: Monitor },
                      ] as const
                    ).map((opt) => {
                      const Icon = opt.icon;
                      const active = themeMode === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          role="menuitemradio"
                          aria-checked={active}
                          onClick={() => handleSelectTheme(opt.id)}
                          className={cn(
                            "flex w-full items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2.5 py-1.5 text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer",
                            active ? "font-medium text-[var(--text-primary)]" : "text-[var(--text-secondary)]"
                          )}
                        >
                          <span className="flex items-center gap-2">
                            <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                            {opt.label}
                          </span>
                          {active && <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" aria-hidden="true" />}
                        </button>
                      );
                    })}
                  </div>
                </>
              )}
            </div>

            {/* Notifications Popover */}
            <div className="relative">
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === "notif" ? null : "notif"))}
                aria-label="Notifications"
                aria-expanded={openMenu === "notif"}
                className="relative flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              >
                <Bell className="h-3.5 w-3.5" aria-hidden="true" />
                {(waitingApproval || unreadCount > 0) && (
                  <span
                    aria-hidden="true"
                    className={cn(
                      "absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full",
                      waitingApproval ? "bg-[var(--warning)]" : "bg-[var(--accent)]"
                    )}
                  />
                )}
              </button>

              {openMenu === "notif" && (
                <>
                  <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
                  <div
                    role="dialog"
                    aria-label="Notifications"
                    className="absolute right-0 top-9 z-40 w-80 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-3"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    <div className="mb-2 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                      <span className="text-[12px] font-medium text-[var(--text-primary)]">
                        Notifications {unreadCount > 0 ? `(${unreadCount})` : ""}
                      </span>
                      <div className="flex items-center gap-2.5 text-[11px]">
                        {unreadCount > 0 && (
                          <button
                            type="button"
                            onClick={markAllActivityRead}
                            className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                          >
                            Mark read
                          </button>
                        )}
                        {recentNotifs.length > 0 && (
                          <button
                            type="button"
                            onClick={() => void clearAllActivity()}
                            className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                          >
                            Clear
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => {
                            setOpenMenu(null);
                            setRoute("activity");
                          }}
                          className="text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                        >
                          All
                        </button>
                      </div>
                    </div>
                    {recentNotifs.length === 0 ? (
                      <p className="py-6 text-[12.5px] text-[var(--text-tertiary)]">
                        All quiet. Events appear as you work.
                      </p>
                    ) : (
                      <ul className="max-h-72 divide-y divide-[var(--border-subtle)] overflow-y-auto">
                        {recentNotifs.map((ev) => {
                          const unread = !readActivityIds.has(ev.id);
                          return (
                            <li key={ev.id}>
                              <button
                                type="button"
                                onClick={() => {
                                  markActivityRead(ev.id);
                                  setOpenMenu(null);
                                  const match = projects.find((p) => p.name === ev.project_name);
                                  if (match) openProject(match.id);
                                  else if (ev.event_type === "visual_verification") setRoute("vision");
                                  else setRoute("activity");
                                }}
                                className="flex w-full items-start gap-2 py-2 text-left hover:bg-[var(--bg-hover)] rounded-[var(--radius-xs)] px-1 -mx-1 cursor-pointer"
                              >
                                <span
                                  aria-hidden="true"
                                  className={cn(
                                    "mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full",
                                    unread ? "bg-[var(--accent)]" : "bg-transparent"
                                  )}
                                />
                                <span className="min-w-0 flex-1">
                                  <span className="block truncate text-[12px] font-medium text-[var(--text-primary)]">
                                    {ev.title}
                                  </span>
                                  <span className="mt-0.5 line-clamp-2 block text-[11.5px] text-[var(--text-secondary)]">
                                    {ev.detail}
                                  </span>
                                </span>
                              </button>
                            </li>
                          );
                        })}
                      </ul>
                    )}
                    <div className="mt-2 border-t border-[var(--border-subtle)] pt-2">
                      <button
                        type="button"
                        onClick={() => {
                          setOpenMenu(null);
                          setOnboardingOpen(true);
                        }}
                        className="w-full rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        Open setup guide
                      </button>
                    </div>
                  </div>
                </>
              )}
            </div>

            <button
              type="button"
              onClick={toggleInspector}
              aria-label={inspectorOpen ? "Close inspector" : "Open inspector"}
              aria-expanded={inspectorOpen}
              title={`Toggle inspector (${isMac ? "⌘" : "Ctrl"}+I)`}
              className={cn(
                "flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] transition-colors cursor-pointer",
                inspectorOpen
                  ? "bg-[var(--bg-elevated)] text-[var(--accent)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              <PanelRight className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
        </header>

        {/* Main Workspace + Dynamic Contextual Inspector */}
        <div className="flex min-h-0 flex-1 overflow-hidden">
          <main className="min-w-0 flex-1 overflow-y-auto overflow-x-hidden">
            {children}
          </main>

          <AnimatePresence initial={false}>
            {inspectorOpen && (
              <motion.aside
                aria-label="Context inspector"
                initial={reduced ? false : { width: 0, opacity: 0 }}
                animate={{ width: 304, opacity: 1 }}
                exit={reduced ? undefined : { width: 0, opacity: 0 }}
                transition={{ duration: 0.2, ease: EASE }}
                className="hidden shrink-0 overflow-hidden border-l border-[var(--border)] bg-[var(--bg-sidebar)] lg:flex lg:flex-col"
              >
                <div className="w-[304px] flex-1 overflow-y-auto px-5 py-5">
                  <div className="mb-4 flex items-center justify-between border-b border-[var(--border-subtle)] pb-3">
                    <span className="type-eyebrow">Inspector</span>
                    <button
                      type="button"
                      onClick={toggleInspector}
                      aria-label="Close inspector"
                      className="rounded-[var(--radius-xs)] p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <X className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                  </div>

                  {selectedAgent && (
                    <InspectorSection title="Selected agent" defaultOpen>
                      <div className="space-y-1.5 text-[12px]">
                        <div className="flex items-center justify-between gap-2">
                          <span className="truncate font-medium text-[var(--text-primary)]">{selectedAgent.label}</span>
                          <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{selectedAgent.status}</span>
                        </div>
                        <p className="text-[11.5px] text-[var(--text-secondary)]">
                          {selectedAgent.assigned_task ?? "No task assigned"}
                        </p>
                        <div className="flex items-center justify-between gap-2 pt-1 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          <span className="truncate">{selectedAgent.id}</span>
                          <CopyMetaButton value={selectedAgent.id} label="agent ID" />
                        </div>
                      </div>
                    </InspectorSection>
                  )}

                  {vision?.pending_approval && (
                    <InspectorSection title="Approvals" count={1} defaultOpen>
                      <p className="text-[12px] text-[var(--text-primary)]">
                        {vision.pending_approval.action_summary}
                      </p>
                      <button
                        type="button"
                        onClick={() => setRoute("vision")}
                        className="mt-2 text-[11.5px] text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                      >
                        Review in Vision
                      </button>
                    </InspectorSection>
                  )}

                  <InspectorSection title="Runtime" defaultOpen>
                    <dl className="space-y-2 text-[12px]">
                      <div className="flex items-center justify-between gap-2">
                        <dt className="text-[var(--text-secondary)]">Connection</dt>
                        <dd className="font-mono text-[11px] text-[var(--text-primary)]">
                          {overview?.connection ?? "offline"}
                        </dd>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <dt className="text-[var(--text-secondary)]">Providers</dt>
                        <dd className="font-mono text-[11px] text-[var(--text-primary)]">
                          {overview?.configured_providers_count ?? 0}
                        </dd>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <dt className="text-[var(--text-secondary)]">Daemons</dt>
                        <dd className="font-mono text-[11px] text-[var(--text-primary)]">
                          {overview?.active_servers.filter((s) => s.alive).length ?? 0}
                        </dd>
                      </div>
                      {overview?.available_memory_gb != null && (
                        <div className="flex items-center justify-between gap-2">
                          <dt className="text-[var(--text-secondary)]">Memory free</dt>
                          <dd className="font-mono text-[11px] text-[var(--text-primary)]">
                            {overview.available_memory_gb.toFixed(1)} GB
                          </dd>
                        </div>
                      )}
                      <div className="flex items-center justify-between gap-2">
                        <dt className="shrink-0 whitespace-nowrap text-[var(--text-secondary)]">Alpha home</dt>
                        <dd className="flex min-w-0 items-center gap-1">
                          <span className="truncate font-mono text-[10.5px] text-[var(--text-primary)]">
                            {overview?.alpha_home_path ?? "~/.alpha"}
                          </span>
                          <CopyMetaButton value={overview?.alpha_home_path ?? "~/.alpha"} label="Alpha home path" />
                        </dd>
                      </div>
                    </dl>
                  </InspectorSection>

                  <InspectorSection title="Workspace" defaultOpen>
                    {activeProject ? (
                      <div className="space-y-1.5 text-[12px]">
                        <p className="font-medium text-[var(--text-primary)]">{activeProject.name}</p>
                        <div className="flex items-center justify-between gap-1.5">
                          <span className="truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                            {activeProject.path}
                          </span>
                          <CopyMetaButton value={activeProject.path} label="workspace path" />
                        </div>
                        <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          {activeProject.branch ?? "no branch"} · {formatRelativeTime(activeProject.last_activity)}
                        </p>
                        <button
                          type="button"
                          onClick={() => setRoute("workspace")}
                          className="mt-1 inline-block text-[11.5px] text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                        >
                          Open workspace
                        </button>
                      </div>
                    ) : (
                      <p className="text-[12px] text-[var(--text-tertiary)]">No project selected.</p>
                    )}
                  </InspectorSection>

                  <InspectorSection title="Agents" count={activeAgents.length} defaultOpen={activeAgents.length > 0}>
                    {activeAgents.length === 0 ? (
                      <p className="text-[12px] text-[var(--text-tertiary)]">Idle — no active sessions.</p>
                    ) : (
                      <ul className="space-y-2">
                        {activeAgents.slice(0, 5).map((a) => (
                          <li key={a.id} className="flex items-center justify-between gap-2 text-[12px]">
                            <span className="truncate text-[var(--text-primary)]">{a.label}</span>
                            <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{a.status}</span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </InspectorSection>

                  <InspectorSection title="Shortcuts" defaultOpen={false}>
                    <dl className="space-y-2 text-[12px] text-[var(--text-secondary)]">
                      <div className="flex items-center justify-between">
                        <dt>Command palette</dt>
                        <dd className="flex gap-1"><Kbd>{isMac ? "⌘" : "Ctrl"}</Kbd><Kbd>K</Kbd></dd>
                      </div>
                      <div className="flex items-center justify-between">
                        <dt>Toggle sidebar</dt>
                        <dd className="flex gap-1"><Kbd>{isMac ? "⌘" : "Ctrl"}</Kbd><Kbd>B</Kbd></dd>
                      </div>
                      <div className="flex items-center justify-between">
                        <dt>Toggle inspector</dt>
                        <dd className="flex gap-1"><Kbd>{isMac ? "⌘" : "Ctrl"}</Kbd><Kbd>I</Kbd></dd>
                      </div>
                      <div className="flex items-center justify-between">
                        <dt>Submit prompt</dt>
                        <dd><Kbd>↵</Kbd></dd>
                      </div>
                      <div className="flex items-center justify-between">
                        <dt>New line</dt>
                        <dd className="flex gap-1"><Kbd>Shift</Kbd><Kbd>↵</Kbd></dd>
                      </div>
                    </dl>
                  </InspectorSection>
                </div>
              </motion.aside>
            )}
          </AnimatePresence>
        </div>
      </div>
    </div>
  );
}
