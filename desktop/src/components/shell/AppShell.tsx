import React, { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Archive,
  Bell,
  Bot,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  FolderGit2,
  FolderPlus,
  Home,
  Mic,
  Monitor,
  Moon,
  PanelLeft,
  PanelRight,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Sun,
  Trash2,
  WifiOff,
  X,
} from "lucide-react";
import { AlphaVisionWordmark, AlphaWordmark } from "../brand/AlphaMark";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { useTheme } from "../../lib/theme";
import type { AppRoute, ThemeMode } from "../../lib/types";
import { cn, formatRelativeTime } from "../../lib/utils";
import { Kbd, StatusBadge } from "../ui";

const CENTER_NAV: {
  id: AppRoute;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  shortcut: string;
}[] = [
  { id: "home", label: "Home", icon: Home, shortcut: "H" },
  { id: "projects", label: "Projects", icon: FolderGit2, shortcut: "P" },
  { id: "agents", label: "Agents", icon: Bot, shortcut: "A" },
  { id: "vision", label: "Desktop", icon: Monitor, shortcut: "D" },
];

const EASE = [0.22, 1, 0.36, 1] as const;
const RAIL_KEY = "alpha-desktop-workspace-rail-open";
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
      // ignore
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
    activeExecution,
    conversations,
    conversationsLoading,
    conversationsError,
    activeConversationId,
    createNewChat,
    selectConversation,
    renameConversation,
    archiveConversation,
    deleteConversation,
    searchConversations,
    setProviderModel,
    refreshing,
    refreshAll,
    refreshSettings,
    openSettingsSection,
    requestProjectsModal,
    setCommandPaletteOpen,
    toggleCommandBar,
    setOnboardingOpen,
    pushToast,
    askConfirm,
  } = useAppStore();
  const { mode: themeMode, resolved, setMode } = useTheme();
  const reduced = useReducedMotion();

  const [railOpen, setRailOpen] = useState<boolean>(() => readBoolPref(RAIL_KEY, true));
  const [inspectorOpen, setInspectorOpen] = useState<boolean>(() => readBoolPref(INSPECTOR_KEY, false));
  const [openMenu, setOpenMenu] = useState<null | "notif" | "conn" | "provider" | "theme" | "workspace">(null);
  const [chatQuery, setChatQuery] = useState("");
  const [chatSearchResults, setChatSearchResults] = useState<typeof conversations | null>(null);
  const [renamingChatId, setRenamingChatId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");

  useEffect(() => {
    const q = chatQuery.trim();
    if (!q) {
      setChatSearchResults(null);
      return;
    }
    let cancelled = false;
    const t = window.setTimeout(() => {
      void searchConversations(q)
        .then((rows) => {
          if (!cancelled) setChatSearchResults(rows);
        })
        .catch(() => {
          if (!cancelled) setChatSearchResults([]);
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [chatQuery, searchConversations]);

  const visibleConversations = chatSearchResults ?? conversations;

  const toggleRail = () => {
    setRailOpen((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(RAIL_KEY, next ? "1" : "0");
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
  const isVisionProduct = route === "vision";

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

      if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.code === "Space") {
        e.preventDefault();
        setOpenMenu(null);
        toggleCommandBar();
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpenMenu(null);
        setCommandPaletteOpen(true);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        toggleRail();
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
          d: "vision",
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
  }, [setCommandPaletteOpen, setRoute, toggleCommandBar]);

  const activeNavRoute: AppRoute =
    route === "workspace" || route === "product" || route === "memory"
      ? "projects"
      : route === "activity"
        ? "agents"
        : route;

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
      await setProviderModel(providerId, model);
      setOpenMenu(null);
      pushToast({ title: `${providerId} model set to ${model}`, tone: "success" });
    } catch (err) {
      pushToast({ title: "Cannot update model offline", description: String(err), tone: "warning" });
    }
  };

  const activeProviderStatus = providers.find((p) => p.id === settings?.default_provider);
  const currentModelLabel =
    activeProviderStatus?.selected_model ||
    settings?.provider_selected_models?.[settings?.default_provider ?? ""] ||
    settings?.default_model ||
    ((overview?.configured_providers_count ?? 0) > 0
      ? `${overview?.configured_providers_count} ready`
      : "No model");

  const showRail = railOpen && route !== "vision";

  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-[var(--bg-app)] text-[var(--text-body)]">
      {/* Floating Dual-Brand Monochrome Header */}
      <div className="shrink-0 px-3 pt-2.5 pb-1">
        <header
          aria-label="Global product header"
          className="relative z-40 flex h-[var(--topbar-height)] w-full items-center justify-between gap-2 rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg-composer)] px-2.5 sm:px-3"
          style={{ boxShadow: "var(--shadow-sm)" }}
        >
          {/* LEFT: Dual Product Switcher (ALPHA CODE / ALPHA VISION) + Optional Rail Toggle */}
          <div className="flex min-w-0 items-center gap-1.5">
            {route !== "vision" && (
              <button
                type="button"
                onClick={toggleRail}
                aria-label={railOpen ? "Hide workspaces rail" : "Show workspaces rail"}
                aria-expanded={railOpen}
                title={`Workspaces (${isMac ? "⌘" : "Ctrl"}+B)`}
                className="hidden h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer sm:inline-flex"
              >
                <PanelLeft className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
            )}

            <div
              role="group"
              aria-label="Product switcher"
              className="flex items-center rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5"
            >
              <button
                type="button"
                onClick={() => {
                  setOpenMenu(null);
                  setRoute("home");
                }}
                aria-current={!isVisionProduct ? "true" : undefined}
                className={cn(
                  "relative flex h-7 items-center rounded-[var(--radius-xs)] px-2 transition-colors cursor-pointer",
                  !isVisionProduct
                    ? "text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
                title="ALPHA CODE (G then H)"
              >
                {!isVisionProduct && (
                  <motion.span
                    layoutId="alpha-product-switch-bg"
                    transition={reduced ? { duration: 0 } : { type: "spring", stiffness: 520, damping: 38, mass: 0.7 }}
                    aria-hidden="true"
                    className="absolute inset-0 rounded-[var(--radius-xs)] bg-[var(--bg-active)]"
                  />
                )}
                <span className="relative z-10 flex items-center">
                  <AlphaWordmark compact />
                </span>
              </button>

              <button
                type="button"
                onClick={() => {
                  setOpenMenu(null);
                  setRoute("vision");
                }}
                aria-current={isVisionProduct ? "true" : undefined}
                className={cn(
                  "relative flex h-7 items-center rounded-[var(--radius-xs)] px-2 transition-colors cursor-pointer",
                  isVisionProduct
                    ? "text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
                title="ALPHA VISION (G then D)"
              >
                {isVisionProduct && (
                  <motion.span
                    layoutId="alpha-product-switch-bg"
                    transition={reduced ? { duration: 0 } : { type: "spring", stiffness: 520, damping: 38, mass: 0.7 }}
                    aria-hidden="true"
                    className="absolute inset-0 rounded-[var(--radius-xs)] bg-[var(--bg-active)]"
                  />
                )}
                <span className="relative z-10 flex items-center">
                  <AlphaVisionWordmark compact />
                </span>
              </button>
            </div>

            {activeProject && (
              <button
                type="button"
                onClick={() => setRoute("workspace")}
                className="hidden max-w-[140px] truncate rounded-[var(--radius-xs)] px-2 py-1 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer xl:inline-flex"
                title={`Active workspace: ${activeProject.path}`}
              >
                {activeProject.name}
              </button>
            )}
          </div>

          {/* CENTER: Primary Navigation */}
          <nav
            aria-label="Primary navigation"
            className="hidden items-center gap-0.5 md:flex"
          >
            {CENTER_NAV.map((item) => {
              const Icon = item.icon;
              const active = activeNavRoute === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => {
                    setOpenMenu(null);
                    setRoute(item.id);
                  }}
                  aria-current={active ? "page" : undefined}
                  title={`${item.label} (G then ${item.shortcut})`}
                  className={cn(
                    "relative flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-[12.5px] transition-colors cursor-pointer whitespace-nowrap",
                    active
                      ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  )}
                >
                  <Icon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>{item.label}</span>
                  {item.id === "agents" && workingAgents > 0 && (
                    <span className="ml-0.5 font-mono text-[10px] text-[var(--text-primary)]">
                      {workingAgents}
                    </span>
                  )}
                  {active && (
                    <motion.span
                      layoutId="alpha-header-pill"
                      transition={reduced ? { duration: 0 } : { duration: 0.18, ease: EASE }}
                      aria-hidden="true"
                      className="absolute inset-x-2.5 bottom-0 h-[1.5px] rounded-full bg-[var(--text-primary)]"
                    />
                  )}
                </button>
              );
            })}
          </nav>

          {/* RIGHT: Status, Model, Voice/Command Bar, Search, Theme, Notifs, Settings, Inspector */}
          <div className="flex shrink-0 items-center gap-1">
            {waitingApproval && (
              <button
                type="button"
                onClick={() => setRoute("vision")}
                className="hidden sm:inline-flex cursor-pointer"
              >
                <StatusBadge tone="warning">Approval</StatusBadge>
              </button>
            )}

            {activeExecution && (
              <span
                className="hidden items-center gap-1.5 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--text-primary)] xl:inline-flex"
                title={activeExecution.stage_label}
              >
                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--text-primary)]" aria-hidden="true" />
                Running
              </span>
            )}

            {overview?.connection !== "connected" && (
              <div className="relative">
                <button
                  type="button"
                  onClick={() => setOpenMenu((m) => (m === "conn" ? null : "conn"))}
                  aria-expanded={openMenu === "conn"}
                  aria-label="Connection diagnostics"
                  className="inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] px-1.5 font-mono text-[10.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
                >
                  <WifiOff className="h-3 w-3" aria-hidden="true" />
                  <span className="hidden lg:inline">
                    {overview?.connection === "degraded" ? "Degraded" : "Offline"}
                  </span>
                </button>
                {openMenu === "conn" && (
                  <>
                    <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
                    <div
                      role="dialog"
                      aria-label="Connection diagnostics"
                      className="absolute right-0 top-9 z-50 w-80 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-4"
                      style={{ boxShadow: "var(--shadow-lg)" }}
                    >
                      <div className="mb-2.5 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                        <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
                          Connection diagnostics
                        </span>
                        <StatusBadge tone="neutral">{overview?.connection ?? "offline"}</StatusBadge>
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

            {/* Model Selector Popover */}
            <div className="relative hidden lg:block">
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === "provider" ? null : "provider"))}
                aria-expanded={openMenu === "provider"}
                aria-label="Models and providers"
                className="inline-flex h-7 max-w-[140px] items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 font-mono text-[10.5px] text-[var(--text-secondary)] hover:border-[var(--border)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              >
                <span
                  aria-hidden="true"
                  className={cn(
                    "h-[5px] w-[5px] shrink-0 rounded-full",
                    (overview?.configured_providers_count ?? 0) > 0
                      ? "bg-[var(--success)]"
                      : "bg-[var(--text-tertiary)]"
                  )}
                />
                <span className="truncate">{currentModelLabel}</span>
              </button>

              {openMenu === "provider" && (
                <>
                  <div className="fixed inset-0 z-30" onClick={() => setOpenMenu(null)} aria-hidden="true" />
                  <div
                    role="dialog"
                    aria-label="Provider availability"
                    className="absolute right-0 top-9 z-50 w-72 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-3"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    <div className="mb-2 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                      <span className="text-[12px] font-medium text-[var(--text-primary)]">Models & providers</span>
                      <button
                        type="button"
                        onClick={() => {
                          setOpenMenu(null);
                          openSettingsSection("providers");
                        }}
                        className="text-[11.5px] text-[var(--text-primary)] underline underline-offset-4 cursor-pointer"
                      >
                        Manage
                      </button>
                    </div>
                    {providers.length === 0 ? (
                      <p className="py-3 text-[12px] text-[var(--text-tertiary)]">
                        Connect through the Tauri desktop shell to detect configured providers and models.
                      </p>
                    ) : (
                      <ul className="max-h-60 space-y-0.5 overflow-y-auto">
                        {providers.map((p) => {
                          const available = p.configured || p.local;
                          return (
                            <li key={p.id}>
                              <button
                                type="button"
                                disabled={!available}
                                onClick={() =>
                                  void handleSelectDefaultModel(
                                    p.id,
                                    p.selected_model || settings?.provider_selected_models?.[p.id] || p.default_model
                                  )
                                }
                                className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] disabled:opacity-45 disabled:cursor-not-allowed cursor-pointer"
                              >
                                <span className="min-w-0">
                                  <span className="block truncate text-[var(--text-primary)]">{p.name}</span>
                                  <span className="block truncate font-mono text-[10px] text-[var(--text-tertiary)]">
                                    {p.selected_model || settings?.provider_selected_models?.[p.id] || p.default_model}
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

            <button
              type="button"
              onClick={() => {
                setOpenMenu(null);
                setCommandPaletteOpen(true);
              }}
              aria-label="Open command search"
              title={`Search & commands (${isMac ? "⌘" : "Ctrl"}+K)`}
              className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
            >
              <Search className="h-3.5 w-3.5" aria-hidden="true" />
            </button>

            <button
              type="button"
              onClick={() => {
                setOpenMenu(null);
                toggleCommandBar();
              }}
              aria-label="Toggle floating voice and command bar"
              title={`Floating command bar (${isMac ? "⌘" : "Ctrl"}+Shift+Space)`}
              className="hidden h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer sm:flex"
            >
              <Mic className="h-3.5 w-3.5" aria-hidden="true" />
            </button>

            {/* Theme Switcher */}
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
                    className="absolute right-0 top-9 z-50 w-36 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-1"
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
                          {active && <Check className="h-3 w-3 text-[var(--text-primary)]" aria-hidden="true" />}
                        </button>
                      );
                    })}
                  </div>
                </>
              )}
            </div>

            {/* Notifications */}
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
                      waitingApproval ? "bg-[var(--warning)]" : "bg-[var(--text-primary)]"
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
                    className="absolute right-0 top-9 z-50 w-80 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-composer)] p-3"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    <div className="mb-2 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                      <span className="text-[12px] font-medium text-[var(--text-primary)]">
                        Notifications {unreadCount > 0 ? `(${unreadCount})` : ""}
                      </span>
                      <div className="flex items-center gap-2.5 text-[11px]">
                        {unreadCount > 0 && (
                          <button type="button" onClick={markAllActivityRead} className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer">
                            Mark read
                          </button>
                        )}
                        {recentNotifs.length > 0 && (
                          <button type="button" onClick={() => void clearAllActivity()} className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer">
                            Clear
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => {
                            setOpenMenu(null);
                            setRoute("activity");
                          }}
                          className="text-[var(--text-primary)] underline underline-offset-4 cursor-pointer"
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
                                    unread ? "bg-[var(--text-primary)]" : "bg-transparent"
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
              onClick={() => {
                setOpenMenu(null);
                setRoute("settings");
              }}
              aria-label="Settings"
              title="Settings (G then S)"
              className={cn(
                "flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] transition-colors cursor-pointer",
                route === "settings"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              <Settings className="h-3.5 w-3.5" aria-hidden="true" />
            </button>

            <button
              type="button"
              onClick={toggleInspector}
              aria-label={inspectorOpen ? "Close inspector" : "Open inspector"}
              aria-expanded={inspectorOpen}
              title={`Toggle inspector (${isMac ? "⌘" : "Ctrl"}+I)`}
              className={cn(
                "hidden h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] transition-colors cursor-pointer lg:flex",
                inspectorOpen
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              <PanelRight className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
        </header>
      </div>

      {/* Body Row: Optional Collapsible Workspace Rail + Main Canvas + Inspector */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <AnimatePresence initial={false}>
          {showRail && (
            <motion.aside
              aria-label="Workspaces rail"
              initial={reduced ? false : { width: 0, opacity: 0 }}
              animate={{ width: 240, opacity: 1 }}
              exit={reduced ? undefined : { width: 0, opacity: 0 }}
              transition={{ duration: 0.18, ease: EASE }}
              className="hidden shrink-0 overflow-hidden border-r border-[var(--border)] bg-[var(--bg-sidebar)] sm:flex sm:flex-col"
            >
              <div className="flex h-full w-[240px] flex-col p-3">
                {/* Independent Conversations Sidebar */}
                <div className="mb-2 flex items-center justify-between px-1">
                  <span className="type-eyebrow">Chats</span>
                  <button
                    type="button"
                    onClick={() => {
                      void createNewChat().then(() => setRoute("home"));
                    }}
                    aria-label="New chat"
                    title="New chat"
                    className="inline-flex h-6 items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer transition-colors"
                  >
                    <Plus className="h-3 w-3" aria-hidden="true" />
                    New
                  </button>
                </div>
                <div className="relative mb-2">
                  <Search className="pointer-events-none absolute left-2 top-1/2 h-3 w-3 -translate-y-1/2 text-[var(--text-tertiary)]" aria-hidden="true" />
                  <input
                    type="text"
                    value={chatQuery}
                    onChange={(e) => setChatQuery(e.target.value)}
                    placeholder="Search chats…"
                    aria-label="Search conversations"
                    className="h-7 w-full rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] pl-6 pr-6 text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
                  />
                  {chatQuery && (
                    <button
                      type="button"
                      onClick={() => setChatQuery("")}
                      aria-label="Clear chat search"
                      className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <X className="h-3 w-3" aria-hidden="true" />
                    </button>
                  )}
                </div>

                <div className="mb-3 min-h-[120px] flex-1 overflow-y-auto border-b border-[var(--border-subtle)] pb-2">
                  {conversationsError ? (
                    <p className="px-1 py-2 text-[11.5px] text-[var(--danger)]">{conversationsError}</p>
                  ) : conversationsLoading && visibleConversations.length === 0 ? (
                    <p className="px-1 py-2 font-mono text-[11px] text-[var(--text-tertiary)]">Loading chats…</p>
                  ) : visibleConversations.length === 0 ? (
                    <p className="px-1 py-3 text-[11.5px] text-[var(--text-tertiary)]">
                      {chatQuery.trim() ? "No matching chats." : "No chats yet. Start one with New."}
                    </p>
                  ) : (
                    <ul className="space-y-0.5" aria-label="Conversation history">
                      {visibleConversations.map((conv) => {
                        const isActive = conv.id === activeConversationId;
                        const isRenaming = renamingChatId === conv.id;
                        return (
                          <li key={conv.id} className="group relative">
                            {isRenaming ? (
                              <form
                                onSubmit={(e) => {
                                  e.preventDefault();
                                  const next = renameDraft.trim();
                                  if (next) void renameConversation(conv.id, next);
                                  setRenamingChatId(null);
                                }}
                                className="flex items-center gap-1 px-1 py-0.5"
                              >
                                <input
                                  type="text"
                                  autoFocus
                                  value={renameDraft}
                                  onChange={(e) => setRenameDraft(e.target.value)}
                                  onKeyDown={(e) => {
                                    if (e.key === "Escape") setRenamingChatId(null);
                                  }}
                                  onBlur={() => setRenamingChatId(null)}
                                  aria-label="Rename conversation"
                                  className="h-7 min-w-0 flex-1 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-composer)] px-2 text-[12px] text-[var(--text-primary)]"
                                />
                              </form>
                            ) : (
                              <div
                                className={cn(
                                  "flex items-center gap-1 rounded-[var(--radius-sm)] px-2 py-1.5 transition-colors",
                                  isActive
                                    ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                )}
                              >
                                <button
                                  type="button"
                                  onClick={() => {
                                    void selectConversation(conv.id);
                                    setRoute("home");
                                  }}
                                  aria-current={isActive ? "true" : undefined}
                                  className="min-w-0 flex-1 text-left cursor-pointer"
                                  title={`${conv.title}${conv.message_count > 0 ? ` (${conv.message_count} messages)` : ""}`}
                                >
                                  <span
                                    className={cn(
                                      "block truncate text-[12px]",
                                      isActive && "font-medium text-[var(--text-primary)]"
                                    )}
                                  >
                                    {conv.title}
                                  </span>
                                  <span className="block truncate font-mono text-[10px] text-[var(--text-tertiary)]">
                                    {conv.message_count} msg · {formatRelativeTime(conv.updated_at)}
                                  </span>
                                </button>
                                <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      setRenameDraft(conv.title);
                                      setRenamingChatId(conv.id);
                                    }}
                                    aria-label={`Rename ${conv.title}`}
                                    title="Rename"
                                    className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] cursor-pointer"
                                  >
                                    <Pencil className="h-3 w-3" aria-hidden="true" />
                                  </button>
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      void archiveConversation(conv.id, true);
                                    }}
                                    aria-label={`Archive ${conv.title}`}
                                    title="Archive"
                                    className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] cursor-pointer"
                                  >
                                    <Archive className="h-3 w-3" aria-hidden="true" />
                                  </button>
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      askConfirm({
                                        title: "Delete conversation?",
                                        description: `Permanently delete "${conv.title}" and all its messages?`,
                                        confirmLabel: "Delete",
                                        danger: true,
                                        onConfirm: async () => {
                                          await deleteConversation(conv.id);
                                        },
                                      });
                                    }}
                                    aria-label={`Delete ${conv.title}`}
                                    title="Delete"
                                    className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-surface)] hover:text-[var(--danger)] cursor-pointer"
                                  >
                                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                                  </button>
                                </div>
                              </div>
                            )}
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </div>

                {/* Workspaces Section */}
                <div className="mb-1.5 flex items-center justify-between px-1">
                  <span className="type-eyebrow">Workspaces</span>
                  <button
                    type="button"
                    onClick={() => requestProjectsModal("create")}
                    aria-label="Create workspace"
                    className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </div>
                {activeWorkspaces.length === 0 ? (
                  <p className="px-1 py-2 text-[11.5px] text-[var(--text-tertiary)]">
                    No workspaces added yet.
                  </p>
                ) : (
                  <ul className="max-h-36 space-y-0.5 overflow-y-auto">
                    {activeWorkspaces.map((p) => (
                      <li key={p.id}>
                        <button
                          type="button"
                          onClick={() => openProject(p.id)}
                          className={cn(
                            "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer",
                            p.id === activeProjectId
                              ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                              : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                          )}
                        >
                          <span className="truncate">{p.name}</span>
                          {p.branch && (
                            <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
                              {p.branch}
                            </span>
                          )}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <div className="mt-2 space-y-1 border-t border-[var(--border-subtle)] pt-2">
                  <button
                    type="button"
                    onClick={() => requestProjectsModal("import")}
                    className="flex w-full items-center gap-2 rounded-[var(--radius-xs)] px-2 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
                    Import repository
                  </button>
                  <button
                    type="button"
                    onClick={() => setRoute("memory")}
                    className="flex w-full items-center justify-between rounded-[var(--radius-xs)] px-2 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <span>Memory</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setRoute("product")}
                    className="flex w-full items-center justify-between rounded-[var(--radius-xs)] px-2 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <span>Product</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setRoute("activity")}
                    className="flex w-full items-center justify-between rounded-[var(--radius-xs)] px-2 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <span>Activity</span>
                  </button>
                </div>
              </div>
            </motion.aside>
          )}
        </AnimatePresence>

        <main className="min-w-0 flex-1 overflow-y-auto overflow-x-hidden pb-14 md:pb-0">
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
                        className="mt-1 inline-block text-[11.5px] text-[var(--text-primary)] underline underline-offset-4 cursor-pointer"
                      >
                        Open workspace
                      </button>
                    </div>
                  ) : (
                    <p className="text-[12px] text-[var(--text-tertiary)]">No project selected.</p>
                  )}
                </InspectorSection>

                <InspectorSection title="Shortcuts" defaultOpen={false}>
                  <dl className="space-y-2 text-[12px] text-[var(--text-secondary)]">
                    <div className="flex items-center justify-between">
                      <dt>Floating command bar</dt>
                      <dd className="flex gap-1"><Kbd>Ctrl</Kbd><Kbd>⇧</Kbd><Kbd>Space</Kbd></dd>
                    </div>
                    <div className="flex items-center justify-between">
                      <dt>Push-to-Talk voice</dt>
                      <dd className="flex gap-1"><Kbd>Ctrl</Kbd><Kbd>Alt</Kbd><Kbd>Space</Kbd></dd>
                    </div>
                    <div className="flex items-center justify-between">
                      <dt>Command palette</dt>
                      <dd className="flex gap-1"><Kbd>{isMac ? "⌘" : "Ctrl"}</Kbd><Kbd>K</Kbd></dd>
                    </div>
                    <div className="flex items-center justify-between">
                      <dt>Workspaces rail</dt>
                      <dd className="flex gap-1"><Kbd>{isMac ? "⌘" : "Ctrl"}</Kbd><Kbd>B</Kbd></dd>
                    </div>
                    <div className="flex items-center justify-between">
                      <dt>Emergency stop</dt>
                      <dd><Kbd>Esc</Kbd></dd>
                    </div>
                  </dl>
                </InspectorSection>
              </div>
            </motion.aside>
          )}
        </AnimatePresence>
      </div>

      {/* Compact / Mobile Bottom Nav (< 768px) */}
      <nav
        aria-label="Mobile navigation"
        className="fixed inset-x-0 bottom-0 z-30 flex h-12 items-center justify-around border-t border-[var(--border)] bg-[var(--bg-sidebar)] md:hidden"
      >
        {[...CENTER_NAV, { id: "settings" as AppRoute, label: "Settings", icon: Settings, shortcut: "S" }].map((item) => {
          const Icon = item.icon;
          const active = activeNavRoute === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setRoute(item.id)}
              aria-current={active ? "page" : undefined}
              className={cn(
                "flex flex-col items-center gap-0.5 px-2 py-1 text-[10px] cursor-pointer",
                active ? "font-medium text-[var(--text-primary)]" : "text-[var(--text-tertiary)]"
              )}
            >
              <Icon className="h-4 w-4" aria-hidden="true" />
              <span>{item.label}</span>
            </button>
          );
        })}
      </nav>
    </div>
  );
}
