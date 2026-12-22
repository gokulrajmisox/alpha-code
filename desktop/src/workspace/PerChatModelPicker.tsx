import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Check, ChevronDown, RefreshCw, Search, Users } from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { DRAFT_CHAT_KEY, useChatModels } from "../lib/chat-model-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";
import { usePermissions } from "../lib/permissions-store";
import type { CliRuntimeDiscovery } from "../lib/types";
import { cn } from "../lib/utils";

interface CatalogModelItem {
  id: string;
  provider: string;
  apiMethod: string;
  detail: string;
  contextWindow: number | null;
  available: boolean;
  fromRoute: boolean;
}

const CLI_LABELS: Record<
  "openai" | "antigravity" | "claude" | "copilot" | "kilo" | "kimi" | "kiro",
  string
> = {
  openai: "ChatGPT CLI",
  antigravity: "Antigravity CLI",
  claude: "Claude CLI",
  copilot: "GitHub Copilot",
  kilo: "Kilo Code",
  kimi: "Kimi Code",
  kiro: "Kiro CLI",
};

const CLI_IDS = [
  "openai",
  "antigravity",
  "claude",
  "copilot",
  "kilo",
  "kimi",
  "kiro",
] as const;
type CliId = (typeof CLI_IDS)[number];

function cliBadge(id: string): string {
  const k = id.toLowerCase();
  if (k.includes("kilo")) return "KL";
  if (k.includes("kimi")) return "KM";
  if (k.includes("kiro")) return "KR";
  if (k.includes("antigravity") || k === "agy") return "AG";
  if (k.includes("copilot")) return "GH";
  if (k.includes("claude") || k.includes("anthropic")) return "CL";
  if (k.includes("openai") || k.includes("chatgpt") || k.includes("codex")) return "OA";
  return "AI";
}

function parseCatalogModels(catalog: Record<string, unknown> | null): CatalogModelItem[] {
  if (!catalog) return [];
  const out: CatalogModelItem[] = [];
  const seen = new Set<string>();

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
      fromRoute: true,
    });
  }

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

export function PerChatModelPicker({
  placement = "up",
  anchorToParent = false,
}: {
  placement?: "up" | "down";
  anchorToParent?: boolean;
}) {
  const { projects, activeProjectId, activeConversation, settings, pushToast } = useAppStore();
  const chatModels = useChatModels();
  const daemon = useDaemonStore();
  const perms = usePermissions();
  const { openSettings } = useLayout();
  const reducedMotion = Boolean(useReducedMotion());

  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [providerFilter, setProviderFilter] = useState<
    "all" | "openai" | "antigravity" | "claude" | "copilot" | "kilo" | "kimi" | "kiro"
  >("all");
  const [showUnavailable, setShowUnavailable] = useState(false);
  const [cliSwitching, setCliSwitching] = useState<string | null>(null);
  const [modelSwitchingKey, setModelSwitchingKey] = useState<string | null>(null);
  const [allRuntimesOpen, setAllRuntimesOpen] = useState(false);
  const [allRuntimes, setAllRuntimes] = useState<CliRuntimeDiscovery[]>([]);

  const wrapRef = useRef<HTMLDivElement | null>(null);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  useEffect(() => {
    if (!open || !isTauriRuntime()) return;
    let active = true;
    void alphaIpc
      .listCliRuntimes()
      .then((rows) => {
        if (active) setAllRuntimes(rows);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const usingDaemon = Boolean(daemon.activeDaemonSessionId);
  const chatKey = usingDaemon
    ? `daemon:${daemon.activeDaemonSessionId}`
    : activeConversation?.id
      ? `local:${activeConversation.id}`
      : DRAFT_CHAT_KEY;
  const savedChatModel = chatModels.getChatModel(chatKey);

  // Restore this conversation's independent Alpha Swarm flag when switching chats.
  useEffect(() => {
    const wantsSwarm = Boolean(savedChatModel?.alpha_swarm);
    if (perms.alphaSwarmSelected !== wantsSwarm) {
      perms.setAlphaSwarmSelected(wantsSwarm);
    }
  }, [chatKey, savedChatModel?.alpha_swarm]);

  const activeModel =
    savedChatModel?.model ||
    (usingDaemon ? daemon.snapshot?.model : activeConversation?.model_id) ||
    settings?.default_model ||
    "Select Model";
  const activeProvider =
    savedChatModel?.provider ||
    (usingDaemon ? daemon.snapshot?.provider : activeConversation?.provider_id) ||
    settings?.default_provider ||
    "engine";
  const isSwarmForThisChat = Boolean(savedChatModel?.alpha_swarm);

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
        fromRoute: false,
      }));
  }, [daemon.modelCatalog, settings?.providers]);

  const hasAnyAvailable = useMemo(
    () => catalogModels.some((m) => m.available),
    [catalogModels]
  );

  const filteredModels = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = catalogModels.filter((m) => {
      if (!showUnavailable && hasAnyAvailable && !q && providerFilter === "all" && !m.available) {
        return false;
      }
      if (providerFilter !== "all") {
        const prov = m.provider.toLowerCase();
        const method = m.apiMethod.toLowerCase();
        if (
          providerFilter === "openai" &&
          !(prov.includes("openai") || prov.includes("chatgpt") || prov.includes("codex") || method.includes("openai"))
        )
          return false;
        if (
          providerFilter === "antigravity" &&
          !(prov.includes("antigravity") || prov === "agy" || method.includes("antigravity") || method === "https")
        )
          return false;
        if (
          providerFilter === "claude" &&
          !(prov.includes("claude") || prov.includes("anthropic") || method.includes("claude") || method.includes("anthropic"))
        )
          return false;
        if (
          providerFilter === "copilot" &&
          !(prov.includes("copilot") || method.includes("copilot"))
        )
          return false;
        if (
          providerFilter === "kilo" &&
          !(prov.includes("kilo") || method.includes("kilo"))
        )
          return false;
        if (
          providerFilter === "kimi" &&
          !(prov.includes("kimi") || method.includes("kimi"))
        )
          return false;
        if (
          providerFilter === "kiro" &&
          !(prov.includes("kiro") || method.includes("kiro"))
        )
          return false;
      }
      if (!q) return true;
      return (
        m.id.toLowerCase().includes(q) ||
        m.provider.toLowerCase().includes(q) ||
        m.apiMethod.toLowerCase().includes(q)
      );
    });
    return [...list].sort((a, b) => Number(b.available) - Number(a.available)).slice(0, 80);
  }, [catalogModels, search, providerFilter, showUnavailable, hasAnyAvailable]);

  const handleQuickConnectCli = async (providerId: CliId) => {
    const info = daemon.cliStatus?.providers.find((p) => p.id === providerId);
    if (info && info.auth_state === "unauthenticated") {
      try {
        const msg = await alphaIpc.launchProviderLogin(providerId);
        pushToast({ tone: "info", title: `${CLI_LABELS[providerId]} Login`, description: msg });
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
      if (res.ok) setOpen(false);
    } finally {
      setCliSwitching(null);
    }
  };

  const popoverPosition =
    placement === "up"
      ? "bottom-[calc(100%+8px)] left-0"
      : "top-[calc(100%+6px)] right-0";

  return (
    <div ref={wrapRef} className={anchorToParent ? undefined : "relative"}>
      <button
        type="button"
        onClick={() => {
          const next = !open;
          setOpen(next);
          if (next && isTauriRuntime()) {
            void daemon.refreshCliStatus();
            if (usingDaemon) void daemon.refreshCatalog();
          }
        }}
        aria-expanded={open}
        title="Select model for this chat only"
        className={cn(
          "inline-flex h-7 max-w-[230px] items-center gap-1.5 rounded-[var(--radius-sm)] border px-2 text-[11.5px] transition-colors cursor-pointer",
          isSwarmForThisChat
            ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
            : open
              ? "border-[var(--accent)] bg-[var(--bg-canvas)] text-[var(--text-primary)]"
              : "border-transparent bg-transparent text-[var(--text-secondary)] hover:border-[var(--border-subtle)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        )}
      >
        {isSwarmForThisChat ? (
          <Users className="h-3 w-3 shrink-0 text-[var(--accent)]" />
        ) : (
          <span className="h-1.5 w-1.5 shrink-0 bg-[var(--accent)]" />
        )}
        <span className="truncate font-mono text-[11.5px]">
          {isSwarmForThisChat ? "Alpha Swarm" : activeModel}
        </span>
        <ChevronDown
          className={cn(
            "h-3 w-3 shrink-0 transition-transform duration-150",
            open && placement === "up" && "rotate-180"
          )}
        />
      </button>

      <AnimatePresence>
        {open && (
          <motion.div
            initial={
              reducedMotion
                ? false
                : { opacity: 0, y: placement === "up" ? 6 : -6, scale: 0.98 }
            }
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={
              reducedMotion
                ? undefined
                : { opacity: 0, y: placement === "up" ? 4 : -4, scale: 0.98 }
            }
            transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
            className={cn("swiss-popover absolute z-40 w-[356px] p-3", popoverPosition)}
          >
            <div className="mb-2 flex items-center justify-between">
              <span className="type-eyebrow">This Chat Model</span>
              <span className="font-mono text-[10.5px] font-semibold uppercase text-[var(--accent)]">
                {isSwarmForThisChat ? "ORCHESTRATOR" : activeProvider}
              </span>
            </div>

            {/* Alpha Swarm (Orchestrator) */}
            <button
              type="button"
              onClick={async () => {
                await chatModels.setChatModel(chatKey, {
                  provider: "alpha-swarm",
                  model: "Alpha Swarm",
                  api_method: "orchestrator",
                  detail: "Multi-agent orchestrator",
                  alpha_swarm: true,
                  context_window: null,
                  capabilities: ["orchestrator", "parallel", "dag"],
                });
                perms.setAlphaSwarmSelected(true);
                void perms.refreshSwarm();
                setOpen(false);
                pushToast({
                  tone: "success",
                  title: "Alpha Swarm selected for this chat",
                  description:
                    perms.swarmAgents.length > 0
                      ? `Ready to coordinate ${perms.swarmAgents.length} connected agent(s).`
                      : "Connect ChatGPT CLI, Antigravity CLI, Claude CLI, or Copilot to execute coordinated tasks.",
                });
              }}
              className={cn(
                "mb-2.5 flex w-full items-center justify-between gap-2 border px-2.5 py-2 text-left transition-colors cursor-pointer",
                isSwarmForThisChat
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
              {isSwarmForThisChat && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />}
            </button>

            {/* CLI Connections Grid */}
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
                  {CLI_IDS.map((cid) => {
                    const info = daemon.cliStatus?.providers.find((p) => p.id === cid);
                    const label = CLI_LABELS[cid];
                    const authState = info?.auth_state ?? (info?.authenticated ? "authenticated" : "unknown");
                    const ready = Boolean(info?.authenticated);
                    const isActive = Boolean(info?.active_for_session);
                    const isConnected = Boolean(info?.connected);
                    return (
                      <button
                        key={cid}
                        type="button"
                        disabled={cliSwitching === cid}
                        title={info?.auth_detail || info?.auth_hint || label}
                        onClick={() => void handleQuickConnectCli(cid)}
                        className={cn(
                          "flex flex-col items-start border px-2 py-1.5 text-left transition-colors cursor-pointer disabled:opacity-50",
                          isActive
                            ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                            : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                        )}
                      >
                        <div className="flex w-full items-center justify-between gap-1">
                          <div className="flex min-w-0 items-center gap-1.5">
                            <span className="inline-flex h-4 w-4 shrink-0 items-center justify-center border border-[var(--border)] bg-[var(--bg-canvas)] font-mono text-[8px] font-semibold text-[var(--text-primary)]">
                              {cliBadge(cid)}
                            </span>
                            <span className="truncate text-[11px] font-semibold text-[var(--text-primary)]">
                              {label}
                            </span>
                          </div>
                          <span
                            className={cn(
                              "h-1.5 w-1.5 shrink-0",
                              isActive
                                ? "bg-[var(--accent)]"
                                : isConnected || ready
                                  ? "bg-[var(--success)]"
                                  : info?.installed && authState === "unknown"
                                    ? "bg-[#A65B00]"
                                    : "bg-[var(--border-strong)]"
                            )}
                          />
                        </div>
                        <div className="mt-0.5 flex w-full items-center justify-between gap-1 font-mono text-[9px] text-[var(--text-secondary)]">
                          <span className="truncate">
                            {cliSwitching === cid
                              ? "Switching…"
                              : isActive
                                ? "Active route"
                                : isConnected
                                  ? "Connected"
                                  : ready
                                    ? "Ready"
                                    : info?.installed && authState === "unknown"
                                      ? "Installed (ACP)"
                                      : info?.installed
                                        ? "Sign in"
                                        : "Not installed"}
                          </span>
                          {info?.version && (
                            <span className="shrink-0 text-[var(--text-tertiary)]">
                              {info.version.replace(/^kiro-cli\s+/i, "")}
                            </span>
                          )}
                        </div>
                        {info?.installed && (info.supports_reasoning || info.supports_tools) && (
                          <div className="mt-1 flex items-center gap-1 font-mono text-[8px] text-[var(--text-tertiary)]">
                            {info.supports_reasoning && (
                              <span className="border border-[var(--border-subtle)] px-1">Reason</span>
                            )}
                            {info.supports_tools && (
                              <span className="border border-[var(--border-subtle)] px-1">Tools</span>
                            )}
                            {info.supports_streaming && (
                              <span className="border border-[var(--border-subtle)] px-1">Stream</span>
                            )}
                          </div>
                        )}
                      </button>
                    );
                  })}
                </div>
                {allRuntimes.length > 0 && (
                  <div className="mt-1.5 border-t border-[var(--border-subtle)] pt-1.5">
                    <button
                      type="button"
                      onClick={() => setAllRuntimesOpen((v) => !v)}
                      className="flex w-full items-center justify-between text-left font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <span>
                        All CLI Runtimes ({allRuntimes.filter((r) => r.installed).length}/{allRuntimes.length} detected)
                      </span>
                      <span>{allRuntimesOpen ? "Hide" : "Show"}</span>
                    </button>
                    {allRuntimesOpen && (
                      <ul className="mt-1.5 max-h-36 space-y-1 overflow-y-auto pr-1">
                        {allRuntimes.map((rt) => (
                          <li
                            key={rt.id}
                            title={rt.executable_path || rt.install_hint}
                            className="flex items-center justify-between gap-2 border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[10px]"
                          >
                            <div className="min-w-0 truncate">
                              <span className="font-mono text-[9px] text-[var(--text-tertiary)] mr-1.5">
                                {rt.tier}
                              </span>
                              <span className="font-medium text-[var(--text-primary)]">
                                {rt.display_name}
                              </span>
                              <span className="ml-1.5 font-mono text-[9px] text-[var(--text-tertiary)]">
                                {rt.protocol}
                              </span>
                            </div>
                            <span
                              className={cn(
                                "shrink-0 font-mono text-[9px]",
                                rt.installed && rt.execution_integrated
                                  ? "text-[var(--success)]"
                                  : rt.installed
                                    ? "text-[var(--text-primary)]"
                                    : "text-[var(--text-tertiary)]"
                              )}
                            >
                              {rt.installed
                                ? rt.execution_integrated
                                  ? "Installed"
                                  : "Detected"
                                : "Missing"}
                            </span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}
              </div>
            )}

            {/* Provider Filter Tabs */}
            <div className="mb-2 flex flex-wrap items-center gap-1">
              {(
                [
                  { id: "all", label: "All" },
                  { id: "openai", label: "ChatGPT" },
                  { id: "antigravity", label: "Antigravity" },
                  { id: "claude", label: "Claude" },
                  { id: "copilot", label: "Copilot" },
                  { id: "kilo", label: "Kilo" },
                  { id: "kimi", label: "Kimi" },
                  { id: "kiro", label: "Kiro" },
                ] as const
              ).map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setProviderFilter(tab.id)}
                  className={cn(
                    "shrink-0 border px-2 py-0.5 font-mono text-[10px] cursor-pointer",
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
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="Filter models or providers…"
                  className="swiss-input h-8 w-full pl-8 pr-2.5 text-[12px]"
                />
              </div>
              {hasAnyAvailable && (
                <button
                  type="button"
                  onClick={() => setShowUnavailable((v) => !v)}
                  title={
                    showUnavailable
                      ? "Show only ready models"
                      : "Show offline/unconfigured models too"
                  }
                  className="btn-secondary btn-sm shrink-0 font-mono text-[10px]"
                >
                  {showUnavailable ? "Ready" : "All"}
                </button>
              )}
            </div>

            {/* Models List (scrollable) */}
            <div className="max-h-56 overflow-y-auto divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)]">
              {filteredModels.length === 0 ? (
                <div className="px-3 py-5 text-center text-[11.5px] text-[var(--text-secondary)]">
                  No live models reported.{" "}
                  <button
                    type="button"
                    onClick={() => {
                      setOpen(false);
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
                    !isSwarmForThisChat &&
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
                        try {
                          if (usingDaemon) {
                            // Always switch provider + model route together so a foreign model ID
                            // is never sent to the previously active provider (e.g., Copilot 400).
                            const effectiveMethod =
                              m.apiMethod && m.apiMethod !== "current" ? m.apiMethod : m.provider;
                            const res =
                              m.fromRoute || (m.provider && m.provider !== "daemon")
                                ? await daemon.setRoute({
                                    model: m.id,
                                    providerLabel: m.provider,
                                    apiMethod: effectiveMethod,
                                    detail: m.detail,
                                  })
                                : await daemon.setModel(m.id);
                            if (!res.ok) {
                              pushToast({
                                tone: "error",
                                title: `Could not switch to ${m.id}`,
                                description:
                                  res.error ||
                                  `Model is not compatible with ${m.provider}. Previous model kept.`,
                              });
                              return;
                            }
                            perms.setAlphaSwarmSelected(false);
                            await chatModels.setChatModel(chatKey, {
                              provider: res.provider || m.provider,
                              model: res.model || m.id,
                              api_method: effectiveMethod,
                              detail: m.detail,
                              alpha_swarm: false,
                              context_window: m.contextWindow,
                              capabilities: [],
                            });
                            pushToast({
                              tone: "success",
                              title: `This chat → ${res.model || m.id}`,
                              description: `Provider: ${res.provider || m.provider} (other chats unchanged)`,
                            });
                          } else {
                            perms.setAlphaSwarmSelected(false);
                            await chatModels.setChatModel(chatKey, {
                              provider: m.provider,
                              model: m.id,
                              api_method: m.apiMethod,
                              detail: m.detail,
                              alpha_swarm: false,
                              context_window: m.contextWindow,
                              capabilities: [],
                            });
                            pushToast({
                              tone: "success",
                              title: `This chat → ${m.id}`,
                              description: `Provider: ${m.provider} (other chats unchanged)`,
                            });
                          }
                          setOpen(false);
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
                          {!m.available && (
                            <span className="text-[var(--warning)]">· offline</span>
                          )}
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
                <div className="flex items-center gap-1">
                  {(["low", "medium", "high"] as const).map((eff) => (
                    <button
                      key={eff}
                      type="button"
                      onClick={() => void daemon.setEffort(eff)}
                      className={cn(
                        "border px-2 py-0.5 font-mono text-[10px] uppercase cursor-pointer",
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
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
