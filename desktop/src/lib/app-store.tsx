import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { alphaIpc } from "./ipc";
import type {
  ActivityEvent,
  AgentsSnapshot,
  AppRoute,
  AppSettings,
  ProjectRecord,
  RuntimeOverview,
  ToastMessage,
  VisionStatus,
} from "./types";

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
  openProject: (projectId: string) => void;
  composerPrefill: string;
  setComposerPrefill: (value: string) => void;
  commandPaletteOpen: boolean;
  setCommandPaletteOpen: (open: boolean) => void;
  onboardingOpen: boolean;
  setOnboardingOpen: (open: boolean) => void;
  overview: RuntimeOverview | null;
  projects: ProjectRecord[];
  agents: AgentsSnapshot | null;
  vision: VisionStatus | null;
  activity: ActivityEvent[];
  settings: AppSettings | null;
  loading: boolean;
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

export function AppStoreProvider({ children }: { children: React.ReactNode }) {
  const [route, setRoute] = useState<AppRoute>("home");
  const [activeProjectId, setActiveProjectId] = useState<string | null>(null);
  const [composerPrefill, setComposerPrefill] = useState("");
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [onboardingOpen, setOnboardingOpen] = useState(false);

  const [overview, setOverview] = useState<RuntimeOverview | null>(null);
  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [agents, setAgents] = useState<AgentsSnapshot | null>(null);
  const [vision, setVision] = useState<VisionStatus | null>(null);
  const [activity, setActivity] = useState<ActivityEvent[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);
  const toastCounter = useRef(0);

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

  const refreshProjects = useCallback(async () => {
    try {
      const list = await alphaIpc.listProjects(true);
      setProjects(list);
      setActiveProjectId((curr) => {
        if (curr && list.some((p) => p.id === curr)) return curr;
        const firstActive = list.find((p) => !p.archived);
        return firstActive?.id ?? null;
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
    try {
      const [ov, proj, ag, vs, act, set] = await Promise.all([
        alphaIpc.getRuntimeOverview(),
        alphaIpc.listProjects(true),
        alphaIpc.getAgentsSnapshot(),
        alphaIpc.getVisionStatus(),
        alphaIpc.listActivity(250),
        alphaIpc.getSettings(),
      ]);
      setOverview(ov);
      setProjects(proj);
      setAgents(ag);
      setVision(vs);
      setActivity(act);
      setSettings(set);
      setActiveProjectId((curr) => {
        if (curr && proj.some((p) => p.id === curr)) return curr;
        return proj.find((p) => !p.archived)?.id ?? null;
      });
      let dismissed = false;
      try {
        dismissed = window.localStorage.getItem(ONBOARDING_KEY) === "1";
      } catch {
        // ignore
      }
      if (!dismissed && ov.connection === "connected" && ov.onboarding_needed) {
        setOnboardingOpen(true);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  // Lightweight polling for live runtime overview/agents when visible (never excessive).
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden) return;
      void refreshAgents();
      void alphaIpc.getRuntimeOverview().then(setOverview).catch(() => {});
    }, 10_000);
    return () => window.clearInterval(id);
  }, [refreshAgents]);

  const openProject = useCallback((projectId: string) => {
    setActiveProjectId(projectId);
    setRoute("workspace");
  }, []);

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
      openProject,
      composerPrefill,
      setComposerPrefill,
      commandPaletteOpen,
      setCommandPaletteOpen,
      onboardingOpen,
      setOnboardingOpen: handleSetOnboardingOpen,
      overview,
      projects,
      agents,
      vision,
      activity,
      settings,
      loading,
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
      activeProjectId,
      openProject,
      composerPrefill,
      commandPaletteOpen,
      onboardingOpen,
      handleSetOnboardingOpen,
      overview,
      projects,
      agents,
      vision,
      activity,
      settings,
      loading,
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
