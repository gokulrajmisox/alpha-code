import React, { useEffect, useState } from "react";
import {
  Activity,
  Bell,
  Bot,
  ChevronLeft,
  ChevronRight,
  Eye,
  FolderGit2,
  Home,
  Moon,
  Search,
  Settings,
  Sun,
  WifiOff,
} from "lucide-react";
import { AlphaWordmark } from "../brand/AlphaMark";
import { useAppStore } from "../../lib/app-store";
import { useTheme } from "../../lib/theme";
import type { AppRoute } from "../../lib/types";
import { cn } from "../../lib/utils";
import { Kbd, StatusBadge } from "../ui";

const NAV_ITEMS: { id: AppRoute; label: string; icon: React.ComponentType<{ className?: string }>; shortcut: string }[] = [
  { id: "home", label: "Home", icon: Home, shortcut: "H" },
  { id: "projects", label: "Projects", icon: FolderGit2, shortcut: "P" },
  { id: "agents", label: "Agents", icon: Bot, shortcut: "A" },
  { id: "vision", label: "Vision", icon: Eye, shortcut: "V" },
  { id: "activity", label: "Activity", icon: Activity, shortcut: "L" },
  { id: "settings", label: "Settings", icon: Settings, shortcut: "S" },
];

export function AppShell({ children }: { children: React.ReactNode }) {
  const {
    route,
    setRoute,
    activeProjectId,
    projects,
    overview,
    agents,
    vision,
    activity,
    setCommandPaletteOpen,
    setOnboardingOpen,
  } = useAppStore();
  const { resolved, setMode } = useTheme();
  const [collapsed, setCollapsed] = useState(false);
  const [notifOpen, setNotifOpen] = useState(false);

  const activeProject = projects.find((p) => p.id === activeProjectId) ?? null;
  const workingAgents = agents?.agents.filter((a) => a.status === "working").length ?? 0;
  const waitingApproval =
    Boolean(vision?.pending_approval) ||
    (agents?.agents.some((a) => a.status === "waiting_approval") ?? false);

  // Global keyboard shortcuts: Cmd/Ctrl+K for palette, Ctrl+B for sidebar, G+<key> navigation.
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
        setCommandPaletteOpen(true);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setCollapsed((c) => !c);
        return;
      }
      if (e.key === "Escape") {
        setNotifOpen(false);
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
          w: "workspace",
          a: "agents",
          v: "vision",
          l: "activity",
          s: "settings",
        };
        const dest = map[e.key.toLowerCase()];
        if (dest) {
          e.preventDefault();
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
  const recentNotifs = activity.slice(0, 6);

  return (
    <div className="flex h-full w-full overflow-hidden bg-[var(--bg-app)] text-[var(--text-primary)]">
      {/* Sidebar */}
      <aside
        aria-label="Primary navigation"
        style={{
          width: collapsed ? "var(--sidebar-collapsed-width)" : "var(--sidebar-width)",
          transition: "width 200ms var(--ease-out-quint)",
        }}
        className="flex shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg-sidebar)]"
      >
        <div
          className={cn(
            "flex h-[var(--topbar-height)] shrink-0 items-center border-b border-[var(--border-subtle)] px-3.5",
            collapsed ? "justify-center" : "justify-between"
          )}
        >
          <button
            type="button"
            onClick={() => setRoute("home")}
            className="flex items-center rounded-[var(--radius-xs)] focus-visible:outline-none cursor-pointer"
            aria-label="ALPHA CODE Home"
          >
            <AlphaWordmark collapsed={collapsed} />
          </button>
          {!collapsed && (
            <button
              type="button"
              onClick={() => setCollapsed(true)}
              aria-label="Collapse sidebar"
              title="Collapse sidebar (Ctrl+B)"
              className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <ChevronLeft className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
        </div>

        <nav className="flex-1 space-y-0.5 overflow-y-auto px-2.5 py-3">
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
                onClick={() => setRoute(item.id)}
                aria-current={active ? "page" : undefined}
                title={collapsed ? `${item.label} (G then ${item.shortcut})` : undefined}
                className={cn(
                  "group relative flex w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 py-2 text-[13.5px] font-medium transition-colors cursor-pointer",
                  collapsed && "justify-center px-0",
                  active
                    ? "bg-[var(--bg-active)] text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full bg-[var(--accent)]"
                  />
                )}
                <Icon
                  className={cn(
                    "h-[17px] w-[17px] shrink-0",
                    active ? "text-[var(--accent)]" : "text-[var(--text-tertiary)] group-hover:text-[var(--text-secondary)]"
                  )}
                  aria-hidden="true"
                />
                {!collapsed && <span className="truncate flex-1 text-left">{item.label}</span>}
                {!collapsed && item.id === "agents" && workingAgents > 0 && (
                  <span className="rounded-full border border-[var(--border)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] font-medium text-[var(--text-body)]">
                    {workingAgents}
                  </span>
                )}
                {!collapsed && item.id === "vision" && vision?.mic_streaming && (
                  <span className="h-2 w-2 rounded-full bg-[var(--error)]" title="Microphone active" />
                )}
                {collapsed && showDot && (
                  <span
                    aria-hidden="true"
                    className={cn(
                      "absolute right-2.5 top-2 h-1.5 w-1.5 rounded-full",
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

        {/* Workspace indicator + collapse expand */}
        <div className="shrink-0 border-t border-[var(--border-subtle)] p-2.5 space-y-2">
          {!collapsed ? (
            <button
              type="button"
              onClick={() => setRoute(activeProject ? "workspace" : "projects")}
              className="flex w-full items-center gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-2 text-left hover:border-[var(--border-strong)] transition-colors cursor-pointer"
            >
              <span
                aria-hidden="true"
                className={cn(
                  "h-2 w-2 shrink-0 rounded-full",
                  overview?.connection === "connected"
                    ? "bg-[var(--success)]"
                    : overview?.connection === "degraded"
                    ? "bg-[var(--warning)]"
                    : "bg-[var(--text-tertiary)]"
                )}
              />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[12px] font-medium text-[var(--text-primary)]">
                  {activeProject ? activeProject.name : "No workspace selected"}
                </span>
                <span className="block truncate text-[11px] text-[var(--text-tertiary)]">
                  {activeProject?.branch
                    ? `Branch: ${activeProject.branch}`
                    : overview?.connection === "connected"
                    ? "Desktop ready"
                    : "Offline preview"}
                </span>
              </span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => setCollapsed(false)}
              aria-label="Expand sidebar"
              title="Expand sidebar (Ctrl+B)"
              className="flex h-9 w-full items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <ChevronRight className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
        </div>
      </aside>

      {/* Main Column */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* Top bar */}
        <header className="flex h-[var(--topbar-height)] shrink-0 items-center justify-between gap-4 border-b border-[var(--border)] bg-[var(--bg-app)] px-5">
          <div className="flex min-w-0 items-center gap-3">
            <span className="truncate text-[13px] font-medium text-[var(--text-secondary)]">
              {route === "workspace" && activeProject ? (
                <span className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setRoute("projects")}
                    className="hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    Projects
                  </button>
                  <span aria-hidden="true" className="text-[var(--text-tertiary)]">/</span>
                  <span className="text-[var(--text-primary)]">{activeProject.name}</span>
                </span>
              ) : (
                <span className="capitalize text-[var(--text-primary)]">{route}</span>
              )}
            </span>

            {waitingApproval && (
              <button
                type="button"
                onClick={() => setRoute("vision")}
                className="cursor-pointer"
              >
                <StatusBadge tone="warning">Waiting for approval</StatusBadge>
              </button>
            )}
            {overview?.connection === "offline" && (
              <StatusBadge tone="neutral" dot={false}>
                <WifiOff className="h-3 w-3" aria-hidden="true" />
                Offline
              </StatusBadge>
            )}
          </div>

          {/* Center command trigger */}
          <button
            type="button"
            onClick={() => setCommandPaletteOpen(true)}
            className="hidden md:flex h-8 w-full max-w-sm items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 text-[12.5px] text-[var(--text-tertiary)] hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)] transition-colors cursor-pointer"
            aria-label="Open command search"
          >
            <span className="flex items-center gap-2 truncate">
              <Search className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>Search projects, actions, or jump…</span>
            </span>
            <span className="flex items-center gap-1 shrink-0">
              <Kbd>{/Mac|iPhone|iPad/i.test(navigator.platform) ? "⌘" : "Ctrl"}</Kbd>
              <Kbd>K</Kbd>
            </span>
          </button>

          {/* Right actions */}
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => setRoute("settings")}
              className="hidden lg:inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              title="Models and providers"
            >
              <span
                aria-hidden="true"
                className={cn(
                  "h-1.5 w-1.5 rounded-full",
                  (overview?.configured_providers_count ?? 0) > 0
                    ? "bg-[var(--success)]"
                    : "bg-[var(--text-tertiary)]"
                )}
              />
              <span>
                {(overview?.configured_providers_count ?? 0) > 0
                  ? `${overview?.configured_providers_count} provider${overview?.configured_providers_count === 1 ? "" : "s"}`
                  : "No provider"}
              </span>
            </button>

            <button
              type="button"
              onClick={() => setMode(resolved === "dark" ? "light" : "dark")}
              aria-label={`Switch to ${resolved === "dark" ? "light" : "dark"} theme`}
              title={`Switch to ${resolved === "dark" ? "light" : "dark"} theme`}
              className="flex h-8 w-8 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {resolved === "dark" ? (
                <Sun className="h-4 w-4" aria-hidden="true" />
              ) : (
                <Moon className="h-4 w-4" aria-hidden="true" />
              )}
            </button>

            <div className="relative">
              <button
                type="button"
                onClick={() => setNotifOpen((v) => !v)}
                aria-label="Notifications"
                aria-expanded={notifOpen}
                className="relative flex h-8 w-8 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Bell className="h-4 w-4" aria-hidden="true" />
                {waitingApproval && (
                  <span
                    aria-hidden="true"
                    className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-[var(--warning)]"
                  />
                )}
              </button>

              {notifOpen && (
                <>
                  <div
                    className="fixed inset-0 z-30"
                    onClick={() => setNotifOpen(false)}
                    aria-hidden="true"
                  />
                  <div
                    role="dialog"
                    aria-label="Recent notifications"
                    className="absolute right-0 top-10 z-40 w-80 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-3"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    <div className="mb-2 flex items-center justify-between">
                      <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
                        Notifications
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          setNotifOpen(false);
                          setRoute("activity");
                        }}
                        className="text-[11.5px] text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        View all
                      </button>
                    </div>
                    {recentNotifs.length === 0 ? (
                      <p className="py-6 text-center text-[12.5px] text-[var(--text-tertiary)]">
                        All quiet. Events will appear here as you work.
                      </p>
                    ) : (
                      <ul className="space-y-1.5">
                        {recentNotifs.map((ev) => (
                          <li
                            key={ev.id}
                            className="rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-2"
                          >
                            <p className="text-[12px] font-medium text-[var(--text-primary)]">
                              {ev.title}
                            </p>
                            <p className="mt-0.5 line-clamp-2 text-[11.5px] text-[var(--text-secondary)]">
                              {ev.detail}
                            </p>
                          </li>
                        ))}
                      </ul>
                    )}
                    <div className="mt-2.5 border-t border-[var(--border-subtle)] pt-2">
                      <button
                        type="button"
                        onClick={() => {
                          setNotifOpen(false);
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
          </div>
        </header>

        {/* Scrollable main content */}
        <main className="flex-1 overflow-y-auto overflow-x-hidden">
          {children}
        </main>
      </div>
    </div>
  );
}
