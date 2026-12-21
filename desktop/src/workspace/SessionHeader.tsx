import { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  Eye,
  FolderCode,
  GitBranch,
  Menu,
  MessageSquare,
  PanelLeftOpen,
  PanelRight,
  RefreshCw,
  Search,
  Shield,
  Users,
} from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout, type WorkspaceMode } from "../lib/layout-store";
import { PRESET_META, usePermissions } from "../lib/permissions-store";
import { cn } from "../lib/utils";

interface CatalogModelItem {
  id: string;
  provider: string;
  apiMethod: string;
  detail: string;
  contextWindow: number | null;
  available: boolean;
  pricingInput: number | null;
  pricingOutput: number | null;
  fromRoute: boolean;
}

const MODE_OPTIONS: { id: WorkspaceMode; label: string; icon: React.ReactNode }[] = [
  { id: "chat", label: "Chat", icon: <MessageSquare className="h-3.5 w-3.5" /> },
  { id: "swarm", label: "Alpha Swarm", icon: <Users className="h-3.5 w-3.5" /> },
  { id: "workflow", label: "Workflow", icon: <GitBranch className="h-3.5 w-3.5" /> },
  { id: "vision", label: "Alpha Vision", icon: <Eye className="h-3.5 w-3.5" /> },
  { id: "project", label: "Project", icon: <FolderCode className="h-3.5 w-3.5" /> },
];

function parseCatalogModels(catalog: Record<string, unknown> | null): CatalogModelItem[] {
  if (!catalog) return [];
  const out: CatalogModelItem[] = [];
  const seen = new Set<string>();

  // 1. Prefer structured `available_model_routes` from `alpha serve` (carries exact
  // provider + api_method so ChatGPT OAuth (`openai`) and Antigravity (`agy`) switch accurately).
  const routes = Array.isArray(catalog.available_model_routes)
    ? catalog.available_model_routes
    : [];
  for (const entry of routes) {
    if (!entry || typeof entry !== "object") continue;
    const rec = entry as Record<string, unknown>;
    const id = String(rec.model ?? rec.id ?? "");
    if (!id) continue;
    const provider = String(rec.provider ?? "daemon");
    const apiMethod = String(rec.api_method ?? provider);
    const key = `${provider}:${apiMethod}:${id}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      id,
      provider,
      apiMethod,
      detail: typeof rec.detail === "string" ? rec.detail : "",
      contextWindow:
        typeof rec.context_window === "number"
          ? rec.context_window
          : typeof rec.context_length === "number"
            ? rec.context_length
            : null,
      available: rec.available !== false,
      pricingInput: typeof rec.pricing_input_per_m === "number" ? rec.pricing_input_per_m : null,
      pricingOutput: typeof rec.pricing_output_per_m === "number" ? rec.pricing_output_per_m : null,
      fromRoute: true,
    });
  }

  // 2. Fallback to `models` / `available_models` when no structured routes were included
  if (out.length === 0) {
    const raw = Array.isArray(catalog.models)
      ? catalog.models
      : Array.isArray(catalog.available_models)
        ? catalog.available_models
        : [];
    for (const entry of raw) {
      if (typeof entry === "string") {
        if (seen.has(entry)) continue;
        seen.add(entry);
        out.push({
          id: entry,
          provider: entry.includes("/") ? entry.split("/")[0] : "daemon",
          apiMethod: "current",
          detail: "",
          contextWindow: null,
          available: true,
          pricingInput: null,
          pricingOutput: null,
          fromRoute: false,
        });
      } else if (entry && typeof entry === "object") {
        const rec = entry as Record<string, unknown>;
        const id = String(rec.id ?? rec.model ?? rec.name ?? "");
        if (!id || seen.has(id)) continue;
        seen.add(id);
        out.push({
          id,
          provider: String(rec.provider ?? rec.owned_by ?? "daemon"),
          apiMethod: String(rec.api_method ?? "current"),
          detail: typeof rec.detail === "string" ? rec.detail : "",
          contextWindow:
            typeof rec.context_window === "number"
              ? rec.context_window
              : typeof rec.context_length === "number"
                ? rec.context_length
                : null,
          available: rec.available !== false,
          pricingInput: typeof rec.pricing_input_per_m === "number" ? rec.pricing_input_per_m : null,
          pricingOutput: typeof rec.pricing_output_per_m === "number" ? rec.pricing_output_per_m : null,
          fromRoute: false,
        });
      }
    }
  }

  return out;
}

function formatNum(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(Math.round(n));
}

interface SessionHeaderProps {
  compactNav?: boolean;
  onOpenMobileSidebar?: () => void;
}

export function SessionHeader({ compactNav = false, onOpenMobileSidebar }: SessionHeaderProps) {
  const {
    projects,
    activeProjectId,
    activeConversation,
    activeExecution,
    settings,
    setProviderModel,
    pushToast,
  } = useAppStore();
  const daemon = useDaemonStore();
  const perms = usePermissions();
  const {
    leftCollapsed,
    rightCollapsed,
    workspaceMode,
    setWorkspaceMode,
    toggleLeftCollapsed,
    toggleRightCollapsed,
    openRightTab,
    openSettings,
  } = useLayout();

  const [modeOpen, setModeOpen] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [permOpen, setPermOpen] = useState(false);
  const [creditOpen, setCreditOpen] = useState(false);
  const [modelSearch, setModelSearch] = useState("");
  const [providerFilter, setProviderFilter] = useState<"all" | "openai" | "antigravity" | "claude" | "copilot">("all");
  const [showUnavailable, setShowUnavailable] = useState(false);
  const [cliSwitching, setCliSwitching] = useState<string | null>(null);
  const [modelSwitchingKey, setModelSwitchingKey] = useState<string | null>(null);

  const modeWrapRef = useRef<HTMLDivElement | null>(null);
  const modelWrapRef = useRef<HTMLDivElement | null>(null);
  const permWrapRef = useRef<HTMLDivElement | null>(null);
  const creditWrapRef = useRef<HTMLDivElement | null>(null);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (modeWrapRef.current && !modeWrapRef.current.contains(e.target as Node)) setModeOpen(false);
      if (modelWrapRef.current && !modelWrapRef.current.contains(e.target as Node)) setModelOpen(false);
      if (permWrapRef.current && !permWrapRef.current.contains(e.target as Node)) setPermOpen(false);
      if (creditWrapRef.current && !creditWrapRef.current.contains(e.target as Node)) setCreditOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setModeOpen(false);
        setModelOpen(false);
        setPermOpen(false);
        setCreditOpen(false);
      }
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const usingDaemon = Boolean(daemon.activeDaemonSessionId);
  const activeModel =
    (usingDaemon ? daemon.snapshot?.model : activeConversation?.model_id) ||
    settings?.default_model ||
    "Select Model";
  const activeProvider =
    (usingDaemon ? daemon.snapshot?.provider : activeConversation?.provider_id) ||
    settings?.default_provider ||
    "engine";

  const catalogModels = useMemo(() => {
    const fromDaemon = parseCatalogModels(daemon.modelCatalog);
    if (fromDaemon.length > 0) return fromDaemon;
    return (settings?.providers ?? [])
      .filter((p) => p.selected_model || p.default_model)
      .map((p) => ({
        id: p.selected_model || p.default_model || p.id,
        provider: p.id,
        apiMethod: p.id,
        detail: p.configured ? "configured" : "not configured",
        contextWindow: null,
        available: p.configured,
        pricingInput: null,
        pricingOutput: null,
        fromRoute: false,
      }));
  }, [daemon.modelCatalog, settings?.providers]);

  const hasAnyAvailable = useMemo(
    () => catalogModels.some((m) => m.available),
    [catalogModels]
  );

  const filteredModels = useMemo(() => {
    const q = modelSearch.trim().toLowerCase();
    const list = catalogModels.filter((m) => {
      if (!showUnavailable && hasAnyAvailable && !q && providerFilter === "all" && !m.available) {
        return false;
      }
      if (providerFilter !== "all") {
        const prov = m.provider.toLowerCase();
        const method = m.apiMethod.toLowerCase();
        if (providerFilter === "openai" && !(prov.includes("openai") || prov.includes("chatgpt") || prov.includes("codex") || method.includes("openai"))) {
          return false;
        }
        if (providerFilter === "antigravity" && !(prov.includes("antigravity") || prov === "agy" || method.includes("antigravity") || method === "https")) {
          return false;
        }
        if (providerFilter === "claude" && !(prov.includes("claude") || prov.includes("anthropic") || method.includes("claude") || method.includes("anthropic"))) {
          return false;
        }
        if (providerFilter === "copilot" && !(prov.includes("copilot") || method.includes("copilot"))) {
          return false;
        }
      }
      if (!q) return true;
      return (
        m.id.toLowerCase().includes(q) ||
        m.provider.toLowerCase().includes(q) ||
        m.apiMethod.toLowerCase().includes(q)
      );
    });
    return [...list].sort((a, b) => Number(b.available) - Number(a.available)).slice(0, 80);
  }, [catalogModels, modelSearch, providerFilter, showUnavailable, hasAnyAvailable]);

  const tokenStats = useMemo(() => {
    if (usingDaemon && daemon.snapshot?.last_tokens) {
      const t = daemon.snapshot.last_tokens;
      const input = Number(t.input_tokens ?? t.input ?? 0) || 0;
      const output = Number(t.output_tokens ?? t.output ?? 0) || 0;
      const cached = Number(t.cache_read_input_tokens ?? t.cached_tokens ?? 0) || 0;
      const total = input + output + cached;
      const budget = daemon.snapshot.effective_budget ?? daemon.snapshot.context_cap ?? null;
      return { input, output, cached, total, budget };
    }
    if (activeExecution?.metrics) {
      const input = activeExecution.metrics.input_tokens || 0;
      const output = activeExecution.metrics.output_tokens || 0;
      return {
        input,
        output,
        cached: 0,
        total: input + output,
        budget: daemon.snapshot?.effective_budget ?? daemon.snapshot?.context_cap ?? null,
      };
    }
    return {
      input: 0,
      output: 0,
      cached: 0,
      total: 0,
      budget: daemon.snapshot?.effective_budget ?? null,
    };
  }, [
    usingDaemon,
    daemon.snapshot?.last_tokens,
    daemon.snapshot?.effective_budget,
    daemon.snapshot?.context_cap,
    activeExecution,
  ]);

  const ctxPct =
    tokenStats.budget && tokenStats.budget > 0
      ? Math.min(100, Math.round((tokenStats.total / tokenStats.budget) * 100))
      : null;

  const usageWindows = useMemo(() => {
    const raw = daemon.accountUsage;
    if (!raw || typeof raw !== "object") return [];
    const out: { label: string; pct: number | null; detail: string }[] = [];
    for (const [k, v] of Object.entries(raw)) {
      if (!v || typeof v !== "object") continue;
      const rec = v as Record<string, unknown>;
      const pct =
        typeof rec.utilization === "number"
          ? Math.round(rec.utilization * (rec.utilization <= 1 ? 100 : 1))
          : typeof rec.used_ratio === "number"
            ? Math.round(rec.used_ratio * 100)
            : null;
      const remaining =
        typeof rec.remaining_credits === "number"
          ? `$${rec.remaining_credits.toFixed(2)} left`
          : typeof rec.reset_at === "string"
            ? `resets ${rec.reset_at}`
            : rec.status
              ? String(rec.status)
              : "";
      out.push({ label: k, pct, detail: remaining });
    }
    return out;
  }, [daemon.accountUsage]);

  const selectedModelMeta = catalogModels.find((m) => m.id === activeModel);
  const estimatedCost =
    selectedModelMeta?.pricingInput != null && selectedModelMeta?.pricingOutput != null
      ? (tokenStats.input / 1_000_000) * selectedModelMeta.pricingInput +
        (tokenStats.output / 1_000_000) * selectedModelMeta.pricingOutput
      : null;

  const primaryUsageWindow = usageWindows[0] ?? null;
  const activeModeMeta = MODE_OPTIONS.find((m) => m.id === workspaceMode) ?? MODE_OPTIONS[0];
  const sessionTitle = usingDaemon
    ? daemon.snapshot?.title || "Active Session"
    : activeConversation?.title || "New Session";

  const CLI_LABELS: Record<"openai" | "antigravity" | "claude" | "copilot", string> = {
    openai: "ChatGPT CLI",
    antigravity: "Antigravity CLI",
    claude: "Claude CLI",
    copilot: "GitHub Copilot",
  };

  const handleQuickConnectCli = async (
    providerId: "openai" | "antigravity" | "claude" | "copilot"
  ) => {
    const info = daemon.cliStatus?.providers.find((p) => p.id === providerId);
    if (info && !info.authenticated) {
      try {
        const msg = await alphaIpc.launchProviderLogin(providerId);
        pushToast({
          tone: "info",
          title: `${CLI_LABELS[providerId]} Login`,
          description: msg,
        });
      } catch (err) {
        pushToast({
          tone: "error",
          title: `${CLI_LABELS[providerId]} Login failed`,
          description: String(err),
        });
      }
      return;
    }
    setCliSwitching(providerId);
    try {
      const res = await daemon.connectProviderCli(providerId, activeProject?.path ?? null);
      pushToast({
        tone: res.ok ? "success" : "warning",
        title: CLI_LABELS[providerId],
        description: res.message,
      });
      if (res.ok) setModelOpen(false);
    } finally {
      setCliSwitching(null);
    }
  };

  return (
    <header className="swiss-canvas relative z-20 flex h-12 shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3">
      {/* Left: Sidebar toggle (when collapsed) + Current Session & Compact Workspace Mode Switcher */}
      <div className="flex min-w-0 items-center gap-2">
        {(leftCollapsed || compactNav) && (
          <button
            type="button"
            onClick={() => {
              if (compactNav && onOpenMobileSidebar) onOpenMobileSidebar();
              else toggleLeftCollapsed();
            }}
            title="Open workspace sidebar (Ctrl+B)"
            aria-label="Open workspace sidebar"
            className="btn-tertiary btn-icon shrink-0"
          >
            {compactNav ? <Menu className="h-4 w-4" /> : <PanelLeftOpen className="h-4 w-4" />}
          </button>
        )}

        {/* Compact Workspace Mode Switcher */}
        <div ref={modeWrapRef} className="relative">
          <button
            type="button"
            onClick={() => {
              setModeOpen((v) => !v);
              setModelOpen(false);
              setCreditOpen(false);
            }}
            aria-expanded={modeOpen}
            title="Switch workspace view"
            className="btn-tertiary btn-sm gap-1.5 text-[var(--text-primary)]"
          >
            <span className="text-[var(--accent)]">{activeModeMeta.icon}</span>
            <span className="font-semibold">{activeModeMeta.label}</span>
            <ChevronDown className="h-3 w-3 text-[var(--text-secondary)]" />
          </button>

          {modeOpen && (
            <div className="swiss-popover absolute left-0 top-[calc(100%+6px)] z-40 w-48 p-1">
              <div className="px-2 py-1 type-eyebrow">Workspace View</div>
              {MODE_OPTIONS.map((m) => {
                const active = workspaceMode === m.id;
                return (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => {
                      setWorkspaceMode(m.id);
                      setModeOpen(false);
                    }}
                    className={cn(
                      "flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left text-[12px] cursor-pointer",
                      active
                        ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                        : "text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    )}
                  >
                    <span className="flex items-center gap-2">
                      {m.icon}
                      <span>{m.label}</span>
                    </span>
                    {active && <Check className="h-3 w-3" />}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <span aria-hidden="true" className="h-4 w-px bg-[var(--border-subtle)]" />

        <div className="flex min-w-0 items-center gap-2">
          <span className="truncate text-[12.5px] font-medium text-[var(--text-primary)] max-w-[200px]">
            {sessionTitle}
          </span>
          {activeProject && (
            <span className="hidden truncate font-mono text-[11px] text-[var(--text-secondary)] md:inline max-w-[140px]">
              / {activeProject.name}
            </span>
          )}
        </div>
      </div>

      {/* Right: Model Selector · Context Usage · Credit Consumption · Right-Panel Toggle */}
      <div className="flex shrink-0 items-center gap-1">
        {/* 2. Model Selector */}
        <div ref={modelWrapRef} className="relative">
          <button
            type="button"
            onClick={() => {
              const next = !modelOpen;
              setModelOpen(next);
              setModeOpen(false);
              setCreditOpen(false);
              setPermOpen(false);
              if (next && isTauriRuntime()) {
                void daemon.refreshCliStatus();
                if (usingDaemon) void daemon.refreshCatalog();
              }
            }}
            aria-expanded={modelOpen}
            title="Select active model, Alpha Swarm orchestrator, or CLI route"
            className={cn(
              "btn-secondary btn-sm max-w-[230px] gap-1.5",
              perms.alphaSwarmSelected && "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
            )}
          >
            {perms.alphaSwarmSelected ? (
              <Users className="h-3 w-3 shrink-0 text-[var(--accent)]" />
            ) : (
              <span className="h-1.5 w-1.5 shrink-0 bg-[var(--accent)]" />
            )}
            <span className="truncate font-mono text-[11.5px]">
              {perms.alphaSwarmSelected ? "Alpha Swarm" : activeModel}
            </span>
            <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" />
          </button>

          {modelOpen && (
            <div className="swiss-popover absolute right-0 top-[calc(100%+6px)] z-40 w-[356px] p-3">
              <div className="mb-2 flex items-center justify-between">
                <span className="type-eyebrow">Model & Orchestrator</span>
                <span className="font-mono text-[10.5px] font-semibold uppercase text-[var(--accent)]">
                  {perms.alphaSwarmSelected ? "ORCHESTRATOR" : activeProvider}
                </span>
              </div>

              {/* Selectable Alpha Swarm (Orchestrator) Entry */}
              <button
                type="button"
                onClick={() => {
                  perms.setAlphaSwarmSelected(true);
                  void perms.refreshSwarm();
                  setModelOpen(false);
                  pushToast({
                    tone: "success",
                    title: "Alpha Swarm (Orchestrator) selected",
                    description:
                      perms.swarmAgents.length > 0
                        ? `Coordinating ${perms.swarmAgents.length} connected agent(s) under your current permission policy.`
                        : "Connect ChatGPT CLI, Antigravity CLI, Claude CLI, or Copilot to execute coordinated tasks.",
                  });
                }}
                className={cn(
                  "mb-2.5 flex w-full items-center justify-between gap-2 border px-2.5 py-2 text-left transition-colors cursor-pointer",
                  perms.alphaSwarmSelected
                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                    : "border-[var(--border-strong)] bg-[var(--bg-canvas)] hover:border-[var(--accent)]"
                )}
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <Users className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                    <span className="truncate text-[12px] font-semibold text-[var(--text-primary)]">
                      Alpha Swarm (Orchestrator)
                    </span>
                    <span className="border border-[var(--accent-border)] bg-[var(--bg-surface)] px-1 py-0.5 font-mono text-[8.5px] font-semibold uppercase text-[var(--accent)]">
                      Multi-Agent
                    </span>
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[10px] text-[var(--text-secondary)]">
                    {perms.swarmAgents.length > 0
                      ? `${perms.swarmAgents.length} ready: ${perms.swarmAgents.map((a) => a.display_name).join(", ")}`
                      : "Coordination layer · detects connected CLI agents"}
                  </div>
                </div>
                {perms.alphaSwarmSelected && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />}
              </button>

              {/* Compact CLI Integrations Grid: ChatGPT · Antigravity · Claude · Copilot */}
              {isTauriRuntime() && (
                <div className="mb-2.5 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2">
                  <div className="mb-1.5 flex items-center justify-between">
                    <span className="type-eyebrow">CLI Connections</span>
                    <button
                      type="button"
                      onClick={() => {
                        void daemon.refreshCliStatus();
                        if (usingDaemon) void daemon.refreshCatalog();
                      }}
                      title="Refresh CLI status and model catalog"
                      className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <RefreshCw className="h-3 w-3" />
                    </button>
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    {(["openai", "antigravity", "claude", "copilot"] as const).map((cid) => {
                      const info = daemon.cliStatus?.providers.find((p) => p.id === cid);
                      const label = CLI_LABELS[cid];
                      const ready = Boolean(info?.authenticated);
                      const isActive = Boolean(info?.active_for_session);
                      return (
                        <button
                          key={cid}
                          type="button"
                          disabled={cliSwitching === cid}
                          onClick={() => void handleQuickConnectCli(cid)}
                          className={cn(
                            "flex flex-col items-start border px-2 py-1.5 text-left transition-colors cursor-pointer disabled:opacity-50",
                            isActive
                              ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                              : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                          )}
                        >
                          <div className="flex w-full items-center justify-between gap-1">
                            <span className="truncate text-[11px] font-semibold text-[var(--text-primary)]">
                              {label}
                            </span>
                            <span
                              className={cn(
                                "h-1.5 w-1.5 shrink-0",
                                isActive
                                  ? "bg-[var(--accent)]"
                                  : ready
                                    ? "bg-[var(--success)]"
                                    : "bg-[var(--border-strong)]"
                              )}
                            />
                          </div>
                          <span className="font-mono text-[9.5px] text-[var(--text-secondary)]">
                            {cliSwitching === cid
                              ? "Switching…"
                              : isActive
                                ? "Active route"
                                : ready
                                  ? "Ready · Switch"
                                  : info?.installed
                                    ? "Click to Login"
                                    : "Not installed"}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Provider Filter Tabs */}
              <div className="mb-2 flex items-center gap-1 overflow-x-auto">
                {(
                  [
                    { id: "all", label: "All" },
                    { id: "openai", label: "ChatGPT" },
                    { id: "antigravity", label: "Antigravity" },
                    { id: "claude", label: "Claude" },
                    { id: "copilot", label: "Copilot" },
                  ] as const
                ).map((tab) => (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => setProviderFilter(tab.id)}
                    className={cn(
                      "px-2 py-0.5 font-mono text-[10px] border cursor-pointer shrink-0",
                      providerFilter === tab.id
                        ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    {tab.label}
                  </button>
                ))}
              </div>

              {/* Search + Available toggle */}
              <div className="mb-2 flex items-center gap-1.5">
                <div className="relative flex-1">
                  <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-secondary)]" />
                  <input
                    autoFocus
                    value={modelSearch}
                    onChange={(e) => setModelSearch(e.target.value)}
                    placeholder="Filter models or providers…"
                    className="swiss-input h-8 w-full pl-8 pr-2.5 text-[12px]"
                  />
                </div>
                {hasAnyAvailable && (
                  <button
                    type="button"
                    onClick={() => setShowUnavailable((v) => !v)}
                    title={showUnavailable ? "Show only ready models" : "Show offline/unconfigured models too"}
                    className="btn-secondary btn-sm shrink-0 font-mono text-[10px]"
                  >
                    {showUnavailable ? "Ready" : "All"}
                  </button>
                )}
              </div>

              {/* Models List */}
              <div className="max-h-56 overflow-y-auto border border-[var(--border-subtle)] divide-y divide-[var(--border-subtle)]">
                {filteredModels.length === 0 ? (
                  <div className="px-3 py-5 text-center text-[11.5px] text-[var(--text-secondary)]">
                    No live models reported.{" "}
                    <button
                      type="button"
                      onClick={() => {
                        setModelOpen(false);
                        openSettings("models");
                      }}
                      className="font-medium text-[var(--accent)] underline cursor-pointer"
                    >
                      Configure providers
                    </button>
                  </div>
                ) : (
                  filteredModels.map((m) => {
                    const rowKey = `${m.provider}:${m.apiMethod}:${m.id}`;
                    const selected =
                      m.id === activeModel &&
                      (m.provider.toLowerCase() === activeProvider.toLowerCase() || !m.fromRoute);
                    const isRowSwitching = modelSwitchingKey === rowKey;
                    return (
                      <button
                        key={rowKey}
                        type="button"
                        disabled={modelSwitchingKey !== null}
                        onClick={async () => {
                          setModelSwitchingKey(rowKey);
                          perms.setAlphaSwarmSelected(false);
                          try {
                            if (usingDaemon || isTauriRuntime()) {
                              const res = m.fromRoute
                                ? await daemon.setRoute({
                                    model: m.id,
                                    providerLabel: m.provider,
                                    apiMethod: m.apiMethod,
                                    detail: m.detail,
                                  })
                                : await daemon.setModel(m.id);
                              if (res.ok) {
                                pushToast({
                                  tone: "success",
                                  title: `Switched to ${res.model || m.id}`,
                                  description: `Provider: ${res.provider || m.provider}`,
                                });
                                setModelOpen(false);
                              } else {
                                pushToast({
                                  tone: "error",
                                  title: "Model switch failed",
                                  description: res.error || "Could not switch model route.",
                                });
                              }
                            } else if (m.provider !== "daemon") {
                              await setProviderModel(m.provider, m.id);
                              setModelOpen(false);
                            }
                          } finally {
                            setModelSwitchingKey(null);
                          }
                        }}
                        className={cn(
                          "flex w-full items-center justify-between gap-2 px-2.5 py-2 text-left cursor-pointer disabled:opacity-60",
                          selected
                            ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                            : "bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                        )}
                      >
                        <div className="min-w-0">
                          <div className="truncate font-mono text-[11.5px] font-medium">
                            {isRowSwitching ? `Switching to ${m.id}…` : m.id}
                          </div>
                          <div className="flex items-center gap-1.5 font-mono text-[10px] text-[var(--text-secondary)]">
                            <span>{m.provider}</span>
                            {m.apiMethod && m.apiMethod !== m.provider && (
                              <span>· {m.apiMethod}</span>
                            )}
                            {m.contextWindow && <span>· {formatNum(m.contextWindow)}</span>}
                            {!m.available && <span className="text-[var(--warning)]">· offline</span>}
                          </div>
                        </div>
                        {selected && <Check className="h-3.5 w-3.5 shrink-0" />}
                      </button>
                    );
                  })
                )}
              </div>

              {usingDaemon && (
                <div className="mt-2.5 flex items-center justify-between border-t border-[var(--border-subtle)] pt-2">
                  <span className="type-eyebrow">Reasoning Effort</span>
                  <div className="flex gap-1">
                    {["low", "medium", "high"].map((eff) => (
                      <button
                        key={eff}
                        type="button"
                        onClick={() => void daemon.setEffort(eff)}
                        className={cn(
                          "px-2 py-0.5 font-mono text-[10px] uppercase cursor-pointer border",
                          daemon.snapshot?.reasoning_effort === eff
                            ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                            : "border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        )}
                      >
                        {eff}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        <span aria-hidden="true" className="mx-1 hidden h-4 w-px bg-[var(--border-subtle)] sm:block" />

        {/* Compact Permission Preset Selector */}
        <div ref={permWrapRef} className="relative">
          <button
            type="button"
            onClick={() => {
              setPermOpen((v) => !v);
              setModelOpen(false);
              setModeOpen(false);
              setCreditOpen(false);
            }}
            aria-expanded={permOpen}
            title="Agent access control preset"
            className={cn(
              "btn-tertiary btn-sm gap-1 font-mono text-[10.5px]",
              perms.effectivePolicy.preset === "full_control" && "text-[var(--error)]",
              perms.pendingApprovals.length > 0 && "text-[var(--warning)]"
            )}
          >
            <Shield className="h-3 w-3" />
            <span>
              {PRESET_META.find((p) => p.id === perms.effectivePolicy.preset)?.short || "ASK"}
            </span>
            {perms.pendingApprovals.length > 0 && (
              <span className="bg-[var(--warning)] px-1 text-[9px] font-bold text-white">
                {perms.pendingApprovals.length}
              </span>
            )}
          </button>

          {permOpen && (
            <div className="swiss-popover absolute right-0 top-[calc(100%+6px)] z-40 w-[264px] p-2">
              <div className="mb-1.5 flex items-center justify-between px-1">
                <span className="type-eyebrow">Access Policy</span>
                <button
                  type="button"
                  onClick={() => {
                    setPermOpen(false);
                    openRightTab("permissions");
                  }}
                  className="font-mono text-[10px] text-[var(--accent)] hover:underline cursor-pointer"
                >
                  Customize
                </button>
              </div>
              <div className="space-y-1">
                {PRESET_META.map((p) => {
                  const active = perms.effectivePolicy.preset === p.id;
                  const sid = usingDaemon
                    ? daemon.activeDaemonSessionId
                    : activeConversation?.id ?? "default";
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => {
                        setPermOpen(false);
                        void perms.applyPreset("session", sid, p.id, false);
                      }}
                      className={cn(
                        "flex w-full items-start justify-between gap-2 border px-2 py-1.5 text-left cursor-pointer",
                        active
                          ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                          : "border-transparent hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      <div className="min-w-0">
                        <div className="text-[11.5px] font-semibold text-[var(--text-primary)]">
                          {p.label}
                        </div>
                        <div className="text-[10px] leading-snug text-[var(--text-secondary)]">
                          {p.description}
                        </div>
                      </div>
                      {active && <Check className="mt-0.5 h-3 w-3 shrink-0 text-[var(--accent)]" />}
                    </button>
                  );
                })}
              </div>
              <div className="mt-2 border-t border-[var(--border-subtle)] pt-1.5">
                <button
                  type="button"
                  onClick={() => {
                    setPermOpen(false);
                    const sid = usingDaemon
                      ? daemon.activeDaemonSessionId
                      : activeConversation?.id ?? "default";
                    void perms.revokeAll("session", sid);
                  }}
                  className="btn-secondary btn-sm w-full border-[var(--error)] text-[var(--error)]"
                >
                  Revoke All Elevated Access
                </button>
              </div>
            </div>
          )}
        </div>

        <span aria-hidden="true" className="mx-0.5 hidden h-4 w-px bg-[var(--border-subtle)] sm:block" />

        {/* 3. Context Usage */}
        <button
          type="button"
          onClick={() => {
            setModelOpen(true);
            setCreditOpen(false);
            setModeOpen(false);
          }}
          title="Context window token utilization"
          className="btn-tertiary btn-sm hidden font-mono text-[11px] sm:inline-flex"
        >
          {ctxPct !== null
            ? `${ctxPct}% CTX`
            : tokenStats.budget
              ? `${formatNum(tokenStats.budget)} CTX`
              : `${formatNum(tokenStats.total)} CTX`}
        </button>

        <span aria-hidden="true" className="mx-0.5 hidden h-4 w-px bg-[var(--border-subtle)] sm:block" />

        {/* 4. Credit Consumption */}
        <div ref={creditWrapRef} className="relative">
          <button
            type="button"
            onClick={() => {
              setCreditOpen((v) => !v);
              setModelOpen(false);
              setModeOpen(false);
              if (usingDaemon && isTauriRuntime()) void daemon.refreshUsage();
            }}
            aria-expanded={creditOpen}
            title="Provider credits & usage"
            className="btn-tertiary btn-sm font-mono text-[11px]"
          >
            {primaryUsageWindow?.pct != null
              ? `QUOTA ${100 - primaryUsageWindow.pct}%`
              : estimatedCost !== null
                ? `~$${estimatedCost.toFixed(4)}`
                : `${formatNum(tokenStats.total)} TOK`}
          </button>

          {creditOpen && (
            <div className="swiss-popover absolute right-0 top-[calc(100%+6px)] z-40 w-[290px] p-3">
              <div className="mb-2 flex items-center justify-between border-b border-[var(--border-subtle)] pb-1.5">
                <span className="type-eyebrow">Credits & Usage</span>
                <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                  {activeProvider}
                </span>
              </div>

              <div className="space-y-2.5 text-[12px]">
                <div className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
                  <div className="flex justify-between">
                    <span className="text-[var(--text-secondary)]">Session Tokens</span>
                    <span className="font-mono font-semibold">{formatNum(tokenStats.total)}</span>
                  </div>
                  <div className="mt-1 flex justify-between font-mono text-[10.5px] text-[var(--text-secondary)]">
                    <span>In: {formatNum(tokenStats.input)}</span>
                    <span>Out: {formatNum(tokenStats.output)}</span>
                  </div>
                  {estimatedCost !== null && (
                    <div className="mt-1.5 flex justify-between border-t border-[var(--border-subtle)] pt-1.5 font-mono text-[10.5px]">
                      <span className="text-[var(--text-secondary)]">Est. Cost</span>
                      <span className="font-semibold">~${estimatedCost.toFixed(4)}</span>
                    </div>
                  )}
                </div>

                {usageWindows.length > 0 ? (
                  <div className="space-y-1.5">
                    <div className="type-eyebrow">Reported Quota</div>
                    {usageWindows.map((w) => (
                      <div
                        key={w.label}
                        className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2"
                      >
                        <div className="flex justify-between font-mono text-[10.5px]">
                          <span className="capitalize font-medium">{w.label}</span>
                          <span className="text-[var(--text-secondary)]">
                            {w.pct !== null ? `${w.pct}% used` : w.detail || "active"}
                          </span>
                        </div>
                        {w.pct !== null && (
                          <div className="mt-1.5 h-1 w-full bg-[var(--border-subtle)]">
                            <div
                              className="h-full bg-[var(--accent)]"
                              style={{ width: `${Math.min(100, w.pct)}%` }}
                            />
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="border border-dashed border-[var(--border-subtle)] p-2.5 text-[11px] leading-[1.45] text-[var(--text-secondary)]">
                    Account credits appear here when reported by your active provider.
                  </div>
                )}

                <button
                  type="button"
                  onClick={() => {
                    setCreditOpen(false);
                    openSettings("credits");
                  }}
                  className="btn-secondary btn-sm w-full"
                >
                  Inspect Full Usage
                </button>
              </div>
            </div>
          )}
        </div>

        <span aria-hidden="true" className="mx-0.5 h-4 w-px bg-[var(--border-subtle)]" />

        {/* 5. Right-Panel Toggle */}
        <button
          type="button"
          onClick={toggleRightCollapsed}
          data-active={!rightCollapsed}
          title="Toggle inspector panel (Ctrl+I)"
          aria-label="Toggle inspector panel"
          className="btn-tertiary btn-icon"
        >
          <PanelRight className="h-4 w-4" />
        </button>
      </div>
    </header>
  );
}
