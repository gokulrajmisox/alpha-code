import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { alphaIpc, isTauriRuntime } from "./ipc";
import { useTheme } from "./theme";
import type {
  ActivityEvent,
  AgentsSnapshot,
  AppRoute,
  AppSettings,
  ExecutionEvent,
  ExecutionRecord,
  ExecutionSessionSummary,
  ProjectRecord,
  RuntimeOverview,
  ToastMessage,
  VisionStatus,
} from "./types";
import { isTerminalExecutionStatus } from "./types";

export type SettingsSection =
  | "general"
  | "appearance"
  | "providers"
  | "accounts"
  | "mcp"
  | "voice"
  | "agents"
  | "permissions"
  | "privacy"
  | "resources"
  | "advanced";

interface ConfirmRequest {
  title: string;
  description: string;
  confirmLabel?: string;
  danger?: boolean;
  onConfirm: () => void | Promise<void>;
}

interface AppStoreValue {
  route: AppRoute;
  setRoute: (route: AppRoute) => void;
  activeProjectId: string | null;
  setActiveProjectId: (id: string | null) => void;
  openProject: (projectId: string) => void;
  selectedAgentId: string | null;
  setSelectedAgentId: (id: string | null) => void;
  settingsSection: SettingsSection;
  setSettingsSection: (s: SettingsSection) => void;
  openSettingsSection: (s: SettingsSection) => void;
  projectsModalRequest: "create" | "import" | null;
  requestProjectsModal: (mode: "create" | "import" | null) => void;
  composerPrefill: string;
  setComposerPrefill: (value: string) => void;
  activeTaskId: string | null;
  setActiveTaskId: (id: string | null) => void;
  activeSessionId: string;
  setActiveSessionId: (id: string) => void;
  newExecutionSession: () => string;
  executions: ExecutionRecord[];
  executionSessions: ExecutionSessionSummary[];
  executionEvents: Record<string, ExecutionEvent[]>;
  activeExecution: ExecutionRecord | null;
  upsertExecution: (rec: ExecutionRecord) => void;
  refreshExecutions: () => Promise<void>;
  selectedExecutionId: string | null;
  setSelectedExecutionId: (id: string | null) => void;
  commandPaletteOpen: boolean;
  setCommandPaletteOpen: (open: boolean) => void;
  commandBarOpen: boolean;
  setCommandBarOpen: (open: boolean) => void;
  toggleCommandBar: () => void;
  onboardingOpen: boolean;
  setOnboardingOpen: (open: boolean) => void;
  overview: RuntimeOverview | null;
  projects: ProjectRecord[];
  agents: AgentsSnapshot | null;
  vision: VisionStatus | null;
  activity: ActivityEvent[];
  readActivityIds: Set<string>;
  markAllActivityRead: () => void;
  markActivityRead: (id: string) => void;
  clearAllActivity: () => Promise<void>;
  settings: AppSettings | null;
  loading: boolean;
  refreshing: boolean;
  error: string | null;
  refreshAll: () => Promise<void>;
  refreshVision: () => Promise<void>;
  refreshAgents: () => Promise<void>;
  refreshProjects: () => Promise<void>;
  refreshActivity: () => Promise<void>;
  refreshSettings: () => Promise<void>;
  toasts: ToastMessage[];
  pushToast: (toast: Omit<ToastMessage, "id">) => void;
  dismissToast: (id: string) => void;
  confirmRequest: ConfirmRequest | null;
  askConfirm: (req: ConfirmRequest) => void;
  closeConfirm: () => void;
}

const AppStoreContext = createContext<AppStoreValue | null>(null);

const ONBOARDING_KEY = "alpha-desktop-onboarding-dismissed";
const READ_IDS_KEY = "alpha-desktop-read-activity-ids";
const LAST_PROJECT_KEY = "alpha-desktop-last-project-id";
const ACTIVE_SESSION_KEY = "alpha-desktop-active-session-id";
const MAX_BUFFERED_EVENTS_PER_EXEC = 300;
const VALID_ROUTES: AppRoute[] = ["home", "projects", "workspace", "agents", "vision", "memory", "product", "activity", "settings"];

function createSessionId(): string {
  return `sess-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

function loadOrCreateSessionId(): string {
  try {
    const existing = window.localStorage.getItem(ACTIVE_SESSION_KEY);
    if (existing && existing.trim()) return existing;
    const created = createSessionId();
    window.localStorage.setItem(ACTIVE_SESSION_KEY, created);
    return created;
  } catch {
    return createSessionId();
  }
}

function routeFromLocation(): AppRoute {
  try {
    const h = window.location.hash.replace(/^#\/?/, "").trim() as AppRoute;
    if (VALID_ROUTES.includes(h)) return h;
  } catch {
    // ignore
  }
  return "home";
}

function loadReadIds(): Set<string> {
  try {
    const raw = window.localStorage.getItem(READ_IDS_KEY);
    if (!raw) return new Set();
    const arr = JSON.parse(raw);
    if (Array.isArray(arr)) return new Set(arr.filter((x): x is string => typeof x === "string"));
  } catch {
    // ignore
  }
  return new Set();
}

export function AppStoreProvider({ children }: { children: React.ReactNode }) {
  const [route, setRouteState] = useState<AppRoute>(routeFromLocation);
  const [activeProjectId, setActiveProjectIdState] = useState<string | null>(() => {
    try {
      return window.localStorage.getItem(LAST_PROJECT_KEY);
    } catch {
      return null;
    }
  });
  const [selectedAgentId, setSelectedAgentId] = useState<string | null>(null);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("general");
  const [projectsModalRequest, setProjectsModalRequest] = useState<"create" | "import" | null>(null);
  const [composerPrefill, setComposerPrefill] = useState("");
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);
  const [activeSessionId, setActiveSessionIdState] = useState<string>(loadOrCreateSessionId);
  const [executions, setExecutions] = useState<ExecutionRecord[]>([]);
  const [executionSessions, setExecutionSessions] = useState<ExecutionSessionSummary[]>([]);
  const [executionEvents, setExecutionEvents] = useState<Record<string, ExecutionEvent[]>>({});
  const [selectedExecutionId, setSelectedExecutionId] = useState<string | null>(null);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [commandBarOpen, setCommandBarOpen] = useState(false);
  const [onboardingOpen, setOnboardingOpen] = useState(false);

  const toggleCommandBar = useCallback(() => {
    if (isTauriRuntime()) {
      void alphaIpc.toggleCommandBar().catch(() => {
        setCommandBarOpen((prev) => !prev);
      });
    } else {
      setCommandBarOpen((prev) => !prev);
    }
  }, []);

  const [overview, setOverview] = useState<RuntimeOverview | null>(null);
  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [agents, setAgents] = useState<AgentsSnapshot | null>(null);
  const [vision, setVision] = useState<VisionStatus | null>(null);
  const [activity, setActivity] = useState<ActivityEvent[]>([]);
  const [readActivityIds, setReadActivityIds] = useState<Set<string>>(loadReadIds);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);
  const toastCounter = useRef(0);
  const themeSyncedRef = useRef(false);
  const { setMode: setThemeMode } = useTheme();

  // Browser/native back & forward history integration via hash routing.
  const setRoute = useCallback((next: AppRoute) => {
    setRouteState(next);
    try {
      const target = `#/${next}`;
      if (window.location.hash !== target) {
        window.history.pushState({ route: next }, "", target);
      }
    } catch {
      // ignore
    }
  }, []);

  useEffect(() => {
    const onPop = () => {
      setRouteState(routeFromLocation());
    };
    window.addEventListener("popstate", onPop);
    window.addEventListener("hashchange", onPop);
    return () => {
      window.removeEventListener("popstate", onPop);
      window.removeEventListener("hashchange", onPop);
    };
  }, []);

  const setActiveProjectId = useCallback((id: string | null) => {
    setActiveProjectIdState(id);
    try {
      if (id) window.localStorage.setItem(LAST_PROJECT_KEY, id);
      else window.localStorage.removeItem(LAST_PROJECT_KEY);
    } catch {
      // ignore
    }
  }, []);

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const pushToast = useCallback(
    (toast: Omit<ToastMessage, "id">) => {
      const id = `toast-${toastCounter.current++}`;
      setToasts((prev) => [...prev.slice(-4), { ...toast, id }]);
      window.setTimeout(() => dismissToast(id), toast.onUndo ? 6000 : 4000);
    },
    [dismissToast]
  );

  const persistReadIds = useCallback((next: Set<string>) => {
    setReadActivityIds(next);
    try {
      window.localStorage.setItem(READ_IDS_KEY, JSON.stringify(Array.from(next).slice(-400)));
    } catch {
      // ignore
    }
  }, []);

  const markActivityRead = useCallback(
    (id: string) => {
      setReadActivityIds((prev) => {
        if (prev.has(id)) return prev;
        const next = new Set(prev);
        next.add(id);
        try {
          window.localStorage.setItem(READ_IDS_KEY, JSON.stringify(Array.from(next).slice(-400)));
        } catch {
          // ignore
        }
        return next;
      });
    },
    []
  );

  const markAllActivityRead = useCallback(() => {
    const next = new Set(readActivityIds);
    for (const ev of activity) next.add(ev.id);
    persistReadIds(next);
  }, [activity, readActivityIds, persistReadIds]);

  const refreshProjects = useCallback(async () => {
    try {
      const list = await alphaIpc.listProjects(true);
      setProjects(list);
      setActiveProjectIdState((curr) => {
        if (curr && list.some((p) => p.id === curr)) return curr;
        return list.find((p) => !p.archived)?.id ?? null;
      });
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const refreshAgents = useCallback(async () => {
    try {
      const snap = await alphaIpc.getAgentsSnapshot();
      setAgents(snap);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const refreshVision = useCallback(async () => {
    try {
      const vs = await alphaIpc.getVisionStatus();
      setVision(vs);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const refreshActivity = useCallback(async () => {
    try {
      const items = await alphaIpc.listActivity(250);
      setActivity(items);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const clearAllActivity = useCallback(async () => {
    try {
      await alphaIpc.clearActivity();
      setActivity([]);
      persistReadIds(new Set());
      pushToast({ title: "Notifications cleared", tone: "info" });
    } catch (e) {
      pushToast({
        title: "Cannot clear notifications offline",
        description: String(e),
        tone: "warning",
      });
    }
  }, [persistReadIds, pushToast]);

  const setActiveSessionId = useCallback((id: string) => {
    setActiveSessionIdState(id);
    try {
      window.localStorage.setItem(ACTIVE_SESSION_KEY, id);
    } catch {
      // ignore
    }
  }, []);

  const newExecutionSession = useCallback(() => {
    const id = createSessionId();
    setActiveSessionId(id);
    return id;
  }, [setActiveSessionId]);

  const upsertExecution = useCallback((rec: ExecutionRecord) => {
    setExecutions((prev) => {
      const idx = prev.findIndex((item) => item.id === rec.id);
      if (idx === -1) return [rec, ...prev].slice(0, 200);
      const existing = prev[idx];
      // Enforce immutable terminal state on frontend mirror too.
      if (isTerminalExecutionStatus(existing.status) && !isTerminalExecutionStatus(rec.status)) {
        return prev;
      }
      const next = prev.slice();
      next[idx] = rec;
      return next;
    });
  }, []);

  const refreshExecutions = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [list, sessions] = await Promise.all([
        alphaIpc.listExecutions(null, 150),
        alphaIpc.listExecutionSessions(50),
      ]);
      setExecutions(list);
      setExecutionSessions(sessions);
    } catch {
      // keep existing state cleanly
    }
  }, []);

  const activeExecution = useMemo(() => {
    return (
      executions.find(
        (e) => e.session_id === activeSessionId && !isTerminalExecutionStatus(e.status)
      ) ?? null
    );
  }, [executions, activeSessionId]);

  // Keep legacy activeTaskId strictly synchronized with authoritative backend state.
  useEffect(() => {
    setActiveTaskId(activeExecution?.id ?? null);
  }, [activeExecution]);

  const refreshSettings = useCallback(async () => {
    try {
      const s = await alphaIpc.getSettings();
      setSettings(s);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const refreshAll = useCallback(async () => {
    setError(null);
    setRefreshing(true);
    try {
      // Load fast local state immediately without stalling on Vision HTTP timeouts.
      const localPromise = Promise.all([
        alphaIpc.listProjects(true),
        alphaIpc.getAgentsSnapshot(),
        alphaIpc.listActivity(250),
        alphaIpc.getSettings(),
        isTauriRuntime() ? alphaIpc.listExecutions(null, 150) : Promise.resolve([]),
        isTauriRuntime() ? alphaIpc.listExecutionSessions(50) : Promise.resolve([]),
      ]).then(([proj, ag, act, set, execs, execSessions]) => {
        setProjects(proj);
        setAgents(ag);
        setActivity(act);
        setSettings(set);
        setExecutions(execs);
        setExecutionSessions(execSessions);
        if (isTauriRuntime() && !themeSyncedRef.current && set.theme) {
          themeSyncedRef.current = true;
          setThemeMode(set.theme);
        }
        setActiveProjectIdState((curr) => {
          if (curr && proj.some((p) => p.id === curr)) return curr;
          return proj.find((p) => !p.archived)?.id ?? null;
        });
        setLoading(false);
      });

      const netPromise = Promise.all([
        alphaIpc.getRuntimeOverview().then((ov) => {
          setOverview(ov);
          let dismissed = false;
          try {
            dismissed = window.localStorage.getItem(ONBOARDING_KEY) === "1";
          } catch {
            // ignore
          }
          if (!dismissed && isTauriRuntime() && ov.onboarding_needed) {
            setOnboardingOpen(true);
          }
        }),
        alphaIpc.getVisionStatus().then(setVision),
      ]);

      await Promise.all([localPromise, netPromise]);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, [setThemeMode]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden) return;
      void refreshAgents();
      void alphaIpc.getRuntimeOverview().then(setOverview).catch(() => {});
    }, 10_000);
    return () => window.clearInterval(id);
  }, [refreshAgents]);

  // Live event-driven refresh from the Tauri Named Pipe daemon bridge (debounced).
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let timer: number | undefined;
    let cancelled = false;
    void listen("alpha://daemon-event", () => {
      if (timer !== undefined) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        void refreshAgents();
        void refreshActivity();
      }, 600);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    }).catch(() => {});
    return () => {
      cancelled = true;
      if (timer !== undefined) window.clearTimeout(timer);
      unlisten?.();
    };
  }, [refreshAgents, refreshActivity]);

  // Authoritative event-driven execution updates (zero polling, bounded buffer).
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listen<ExecutionEvent>("alpha://execution-event", (msg) => {
      const ev = msg.payload;
      if (!ev || !ev.execution_id) return;
      setExecutionEvents((prev) => {
        const list = prev[ev.execution_id] ?? [];
        if (list.some((item) => item.sequence_number === ev.sequence_number)) {
          return prev;
        }
        const nextList = [...list, ev].slice(-MAX_BUFFERED_EVENTS_PER_EXEC);
        return { ...prev, [ev.execution_id]: nextList };
      });

      const stage = typeof ev.payload?.stage === "string" ? ev.payload.stage : undefined;
      const delta = typeof ev.payload?.delta === "string" ? ev.payload.delta : undefined;
      const outOverride =
        typeof ev.payload?.output_text === "string" ? ev.payload.output_text : undefined;
      const errMsg = typeof ev.payload?.error === "string" ? ev.payload.error : undefined;
      const stopReason =
        typeof ev.payload?.stop_reason === "string" ? ev.payload.stop_reason : undefined;
      const warningsArr = Array.isArray(ev.payload?.warnings)
        ? ev.payload.warnings.filter((w): w is string => typeof w === "string")
        : undefined;
      const metricsRaw = ev.payload?.metrics as ExecutionRecord["metrics"] | undefined;

      setExecutions((prev) => {
        const idx = prev.findIndex((item) => item.id === ev.execution_id);
        if (idx === -1) {
          // Fetch full record once when we observe an event for an unknown execution.
          void refreshExecutions();
          return prev;
        }
        const curr = prev[idx];
        // Terminal states are strictly immutable.
        if (isTerminalExecutionStatus(curr.status) && !isTerminalExecutionStatus(ev.status)) {
          return prev;
        }
        const next = prev.slice();
        next[idx] = {
          ...curr,
          status: isTerminalExecutionStatus(curr.status) ? curr.status : ev.status,
          stage_label: stage ?? curr.stage_label,
          updated_at: ev.timestamp,
          completed_at: isTerminalExecutionStatus(ev.status)
            ? curr.completed_at ?? ev.timestamp
            : curr.completed_at,
          output_text:
            outOverride !== undefined
              ? outOverride
              : delta !== undefined
                ? curr.output_text + delta
                : curr.output_text,
          error_message: errMsg ?? curr.error_message,
          stop_reason: stopReason ?? curr.stop_reason,
          warnings: warningsArr && warningsArr.length > 0 ? warningsArr : curr.warnings,
          metrics: metricsRaw ?? curr.metrics,
        };
        return next;
      });

      if (isTerminalExecutionStatus(ev.status)) {
        void refreshExecutions();
        void refreshActivity();
      }
    })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [refreshExecutions, refreshActivity]);

  const openProject = useCallback(
    (projectId: string) => {
      setActiveProjectId(projectId);
      setRoute("workspace");
    },
    [setActiveProjectId, setRoute]
  );

  const openSettingsSection = useCallback(
    (s: SettingsSection) => {
      setSettingsSection(s);
      setRoute("settings");
    },
    [setRoute]
  );

  const requestProjectsModal = useCallback(
    (mode: "create" | "import" | null) => {
      setProjectsModalRequest(mode);
      if (mode) setRoute("projects");
    },
    [setRoute]
  );

  const handleSetOnboardingOpen = useCallback((open: boolean) => {
    setOnboardingOpen(open);
    if (!open) {
      try {
        window.localStorage.setItem(ONBOARDING_KEY, "1");
      } catch {
        // ignore
      }
    }
  }, []);

  const value = useMemo<AppStoreValue>(
    () => ({
      route,
      setRoute,
      activeProjectId,
      setActiveProjectId,
      openProject,
      selectedAgentId,
      setSelectedAgentId,
      settingsSection,
      setSettingsSection,
      openSettingsSection,
      projectsModalRequest,
      requestProjectsModal,
      composerPrefill,
      setComposerPrefill,
      activeTaskId,
      setActiveTaskId,
      activeSessionId,
      setActiveSessionId,
      newExecutionSession,
      executions,
      executionSessions,
      executionEvents,
      activeExecution,
      upsertExecution,
      refreshExecutions,
      selectedExecutionId,
      setSelectedExecutionId,
      commandPaletteOpen,
      setCommandPaletteOpen,
      commandBarOpen,
      setCommandBarOpen,
      toggleCommandBar,
      onboardingOpen,
      setOnboardingOpen: handleSetOnboardingOpen,
      overview,
      projects,
      agents,
      vision,
      activity,
      readActivityIds,
      markAllActivityRead,
      markActivityRead,
      clearAllActivity,
      settings,
      loading,
      refreshing,
      error,
      refreshAll,
      refreshVision,
      refreshAgents,
      refreshProjects,
      refreshActivity,
      refreshSettings,
      toasts,
      pushToast,
      dismissToast,
      confirmRequest,
      askConfirm: setConfirmRequest,
      closeConfirm: () => setConfirmRequest(null),
    }),
    [
      route,
      setRoute,
      activeProjectId,
      setActiveProjectId,
      openProject,
      selectedAgentId,
      settingsSection,
      openSettingsSection,
      projectsModalRequest,
      requestProjectsModal,
      composerPrefill,
      activeTaskId,
      activeSessionId,
      setActiveSessionId,
      newExecutionSession,
      executions,
      executionSessions,
      executionEvents,
      activeExecution,
      upsertExecution,
      refreshExecutions,
      selectedExecutionId,
      commandPaletteOpen,
      commandBarOpen,
      toggleCommandBar,
      onboardingOpen,
      handleSetOnboardingOpen,
      overview,
      projects,
      agents,
      vision,
      activity,
      readActivityIds,
      markAllActivityRead,
      markActivityRead,
      clearAllActivity,
      settings,
      loading,
      refreshing,
      error,
      refreshAll,
      refreshVision,
      refreshAgents,
      refreshProjects,
      refreshActivity,
      refreshSettings,
      toasts,
      pushToast,
      dismissToast,
      confirmRequest,
    ]
  );

  return <AppStoreContext.Provider value={value}>{children}</AppStoreContext.Provider>;
}

export function useAppStore(): AppStoreValue {
  const ctx = useContext(AppStoreContext);
  if (!ctx) throw new Error("useAppStore must be used inside AppStoreProvider");
  return ctx;
}
