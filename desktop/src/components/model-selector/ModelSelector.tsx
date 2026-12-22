import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowUpRight,
  Check,
  Clock,
  Cpu,
  Eye,
  RefreshCw,
  Search,
  Star,
  X,
} from "lucide-react";
import { ALPHA_EASE } from "../../design-system";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { useDaemonStore } from "../../lib/daemon-store";
import type {
  DiscoveredModelInfo,
  ModelDiscoveryResult,
  OrchestrationConfig,
  ProviderRegistryEntry,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { ContextualPopover } from "../studio/ContextualPopover";
import { ProviderSelector } from "../studio/ProviderSelector";

const RECENT_MODELS_KEY = "alpha-studio-recent-models-v1";
const MAX_RECENT = 6;

const VISION_NAME_HINTS = [
  "gpt-4o",
  "gpt-5",
  "claude-3",
  "claude-4",
  "gemini",
  "qwen-vl",
  "qwen2.5-vl",
  "qwen3-vl",
  "llava",
  "pixtral",
  "vision",
  "vl-",
  "-vl",
];

function matchesVisionSupport(
  supportsVision: boolean | null,
  modelId: string
): boolean {
  if (supportsVision === true) return true;
  const lower = modelId.trim().toLowerCase();
  return VISION_NAME_HINTS.some((hint) => lower.includes(hint));
}

export interface RecentModelEntry {
  providerId: string;
  providerName: string;
  model: string;
  usedAt: number;
}

export interface ModelSelectorSelection {
  providerId: string;
  model: string;
  supportsVision?: boolean | null;
}

interface ModelRowItem {
  key: string;
  providerId: string;
  providerName: string;
  modelId: string;
  displayName: string;
  available: boolean;
  isDefault: boolean;
  local: boolean;
  contextLength: number | null;
  supportsVision: boolean | null;
  supportsTools: boolean | null;
  supportsStreaming: boolean | null;
  supportsChat: boolean | null;
  pricingInputPerM: number | null;
  pricingOutputPerM: number | null;
  inferenceProviders: string[];
  ownedBy: string | null;
  source: "default" | "selected" | "manual" | "discovered";
}

function loadLocalRecentModels(): RecentModelEntry[] {
  try {
    const raw = window.localStorage.getItem(RECENT_MODELS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (x): x is RecentModelEntry =>
          x &&
          typeof x.providerId === "string" &&
          typeof x.model === "string" &&
          typeof x.providerName === "string"
      )
      .slice(0, MAX_RECENT);
  } catch {
    return [];
  }
}

function saveLocalRecentModel(entry: RecentModelEntry): RecentModelEntry[] {
  const prev = loadLocalRecentModels().filter(
    (r) => !(r.providerId === entry.providerId && r.model === entry.model)
  );
  const next = [entry, ...prev].slice(0, MAX_RECENT);
  try {
    window.localStorage.setItem(RECENT_MODELS_KEY, JSON.stringify(next));
  } catch {
    // ignore storage quota errors
  }
  return next;
}

function sanitizeDiscoveryError(raw: string): { headline: string; detail: string } {
  const text = raw.replace(/<[^>]*>/g, " ").replace(/\\n/g, " ").replace(/\s+/g, " ").trim();
  const lower = text.toLowerCase();
  if (lower.includes("401") || lower.includes("unauthorized") || lower.includes("invalid api key") || lower.includes("api_key_invalid")) {
    return {
      headline: "Authentication required",
      detail: "Credentials for this provider were rejected. Update them in Provider Management.",
    };
  }
  if (lower.includes("429") || lower.includes("rate limit")) {
    return {
      headline: "Rate limit reached",
      detail: "Too many discovery requests. Wait a moment and retry.",
    };
  }
  if (lower.includes("connection refused") || lower.includes("econnrefused") || lower.includes("unreachable") || lower.includes("offline")) {
    return {
      headline: "Provider unavailable",
      detail: "Could not reach this provider endpoint. Ensure the service is running and retry.",
    };
  }
  const jsonStart = text.indexOf("{");
  let clean = jsonStart > 0 ? text.slice(0, jsonStart).replace(/:\s*$/, "").trim() : text;
  if (jsonStart >= 0) {
    try {
      const parsed = JSON.parse(text.slice(jsonStart));
      const inner =
        parsed?.error?.message ||
        (typeof parsed?.error === "string" ? parsed.error : "") ||
        parsed?.message ||
        "";
      if (inner) clean = String(inner).slice(0, 140);
    } catch {
      clean = clean.slice(0, 140);
    }
  }
  return {
    headline: "Provider unavailable",
    detail: clean.slice(0, 140) || "The selected provider's models could not be loaded.",
  };
}

function formatContextK(tokens: number | null): string | null {
  if (!tokens || tokens <= 0) return null;
  if (tokens >= 1_000_000) return `${(tokens / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
  return `${Math.round(tokens / 1000)}k`;
}

function verifiedCostTag(row: {
  local: boolean;
  pricingInputPerM: number | null;
  pricingOutputPerM: number | null;
}): "local" | "free" | "paid" | null {
  if (row.local) return "local";
  if (row.pricingInputPerM === 0 && row.pricingOutputPerM === 0) return "free";
  if (row.pricingInputPerM != null && row.pricingInputPerM > 0) return "paid";
  return null;
}

// Session-level discovery cache so reopening the selector feels instant
const discoveryCache = new Map<string, ModelDiscoveryResult>();

export interface ModelSelectorProps {
  open: boolean;
  anchorRef: React.RefObject<HTMLElement | null>;
  selectedProviderId: string | null;
  selectedModel: string;
  onSelect: (selection: ModelSelectorSelection | null) => void;
  onClose: (restoreFocus?: boolean) => void;
  onOpenSettings: () => void;
  providersFallback?: {
    id: string;
    name: string;
    description: string;
    env_var: string;
    configured: boolean;
    local: boolean;
    default_model: string;
  }[];
  align?: "left" | "right" | "center";
  placement?: "top" | "bottom" | "auto";
  width?: number;
  maxHeight?: number;
  title?: string;
  /** Restrict list strictly to verified vision-capable models (e.g. ALPHA VISION). */
  visionOnly?: boolean;
  /** When false, selections do not mutate global chat/orchestrator recents or favorites. */
  persistGlobalHistory?: boolean;
}

/**
 * Upgraded unified Model Selector instrument.
 * Features:
 * - Backend-persisted favorites & recents (`desktop-orchestration.json`)
 * - Live provider rail & `/models` discovery refresh
 * - Verified capability metadata (`ctx`, `tools`, `vision`, `stream`)
 * - Honest `local` / `free` / `paid` tags only when pricing metadata exists
 * - Optional strict `visionOnly` filtering for ALPHA VISION independence
 * - Full keyboard navigation (ArrowUp/ArrowDown/Enter/Escape)
 */
export function ModelSelector({
  open,
  anchorRef,
  selectedProviderId,
  selectedModel,
  onSelect,
  onClose,
  onOpenSettings,
  providersFallback = [],
  align = "right",
  placement = "top",
  width = 620,
  maxHeight = 480,
  title,
  visionOnly = false,
  persistGlobalHistory = true,
}: ModelSelectorProps) {
  const reduced = useReducedMotion();
  const { modelCatalog: daemonCatalog } = useDaemonStore();
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const listParentRef = useRef<HTMLDivElement | null>(null);

  const [registry, setRegistry] = useState<ProviderRegistryEntry[]>([]);
  const [activeProvider, setActiveProvider] = useState<string | "all">("all");
  const [query, setQuery] = useState("");
  const [loadingRegistry, setLoadingRegistry] = useState(false);
  const [discovering, setDiscovering] = useState<string | null>(null);
  const [discoveryMap, setDiscoveryMap] = useState<Record<string, ModelDiscoveryResult>>(() => {
    const seed: Record<string, ModelDiscoveryResult> = {};
    discoveryCache.forEach((v, k) => {
      seed[k] = v;
    });
    return seed;
  });
  const [recent, setRecent] = useState<RecentModelEntry[]>(() => loadLocalRecentModels());
  const [favorites, setFavorites] = useState<string[]>([]);
  const [hoveredRow, setHoveredRow] = useState<ModelRowItem | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [manualModelDraft, setManualModelDraft] = useState("");
  const [savingManual, setSavingManual] = useState(false);
  const [manualError, setManualError] = useState<string | null>(null);

  const effectiveProviders = useMemo<ProviderRegistryEntry[]>(() => {
    if (registry.length > 0) return registry;
    return providersFallback.map((p) => ({
      ...p,
      protocol: p.id === "ollama" ? "ollama_native" : "openai_compatible",
      base_url: "",
      custom: false,
      capabilities: {
        streaming: true,
        tool_calling: false,
        vision: false,
        structured_output: false,
        context_window: 0,
        output_limit: 0,
      },
    }));
  }, [registry, providersFallback]);

  const syncOrchMeta = useCallback(async (provs: ProviderRegistryEntry[]) => {
    if (!isTauriRuntime() || !persistGlobalHistory) return;
    try {
      const cfg: OrchestrationConfig = await alphaIpc.getOrchestrationConfig();
      setFavorites(cfg.favorite_models ?? []);
      if (cfg.recent_models?.length) {
        const mapped: RecentModelEntry[] = cfg.recent_models.slice(0, MAX_RECENT).map((r) => ({
          providerId: r.provider_id,
          providerName: provs.find((p) => p.id === r.provider_id)?.name ?? r.provider_id,
          model: r.model_id,
          usedAt: r.used_at_ms,
        }));
        setRecent(mapped);
      }
    } catch {
      // Keep local fallback quietly
    }
  }, [persistGlobalHistory]);

  const loadRegistry = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setLoadingRegistry(true);
    try {
      const list = await alphaIpc.listProvidersRegistry();
      setRegistry(list);
      void syncOrchMeta(list);
    } catch {
      // Keep fallback honestly without inventing entries
    } finally {
      setLoadingRegistry(false);
    }
  }, [syncOrchMeta]);

  const discoverProvider = useCallback(async (providerId: string, force = false) => {
    if (!isTauriRuntime()) return;
    if (!force && discoveryCache.has(providerId)) {
      const cached = discoveryCache.get(providerId)!;
      setDiscoveryMap((prev) => (prev[providerId] === cached ? prev : { ...prev, [providerId]: cached }));
      return;
    }
    setDiscovering(providerId);
    try {
      const res = await alphaIpc.discoverProviderModels(providerId);
      discoveryCache.set(providerId, res);
      setDiscoveryMap((prev) => ({ ...prev, [providerId]: res }));
    } catch (err) {
      const errRes: ModelDiscoveryResult = {
        provider_id: providerId,
        endpoint: "",
        reachable: false,
        status_code: null,
        models: [],
        message: String(err),
      };
      setDiscoveryMap((prev) => ({ ...prev, [providerId]: errRes }));
    } finally {
      setDiscovering((curr) => (curr === providerId ? null : curr));
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setActiveIndex(0);
    setHoveredRow(null);
    if (persistGlobalHistory) {
      setRecent(loadLocalRecentModels());
    }
    setActiveProvider(selectedProviderId || "all");
    void loadRegistry();
    const timer = window.setTimeout(() => searchInputRef.current?.focus({ preventScroll: true }), 20);
    return () => window.clearTimeout(timer);
  }, [open, selectedProviderId, loadRegistry, persistGlobalHistory]);

  useEffect(() => {
    if (!open || activeProvider === "all") return;
    const spec = effectiveProviders.find((p) => p.id === activeProvider);
    if (!spec) return;
    if (spec.configured || spec.local) {
      void discoverProvider(spec.id, false);
    }
  }, [open, activeProvider, effectiveProviders, discoverProvider]);

  const countsByProvider = useMemo(() => {
    const map: Record<string, number> = {};
    for (const [id, res] of Object.entries(discoveryMap)) {
      if (res.models.length > 0) map[id] = res.models.length;
    }
    return map;
  }, [discoveryMap]);

  const activeProviderEntry = useMemo(
    () => (activeProvider === "all" ? null : effectiveProviders.find((p) => p.id === activeProvider) ?? null),
    [activeProvider, effectiveProviders]
  );

  const activeDiscovery = activeProvider !== "all" ? discoveryMap[activeProvider] : undefined;

  const allUnfilteredRows = useMemo<ModelRowItem[]>(() => {
    const providersToShow =
      activeProvider === "all"
        ? effectiveProviders.filter((p) => p.configured || p.local)
        : effectiveProviders.filter((p) => p.id === activeProvider);

    const rows: ModelRowItem[] = [];
    const seen = new Set<string>();

    for (const p of providersToShow) {
      const available = p.configured || p.local;
      const disc = discoveryMap[p.id];
      const pushSimple = (modelId: string, source: "selected" | "manual" | "default") => {
        const clean = modelId.trim();
        if (!clean) return;
        const key = `${p.id}::${clean}`;
        if (seen.has(key)) return;
        seen.add(key);
        const matchedDisc = disc?.models.find((m) => m.id === clean);
        rows.push({
          key,
          providerId: p.id,
          providerName: p.name,
          modelId: clean,
          displayName: matchedDisc?.name || clean,
          available,
          isDefault: clean === p.default_model,
          local: p.local,
          contextLength: matchedDisc?.context_length ?? (p.capabilities.context_window || null),
          supportsVision: matchedDisc?.supports_vision ?? (p.capabilities.vision || null),
          supportsTools: matchedDisc?.supports_tools ?? (p.capabilities.tool_calling || null),
          supportsStreaming: matchedDisc?.supports_streaming ?? (p.capabilities.streaming || null),
          supportsChat: matchedDisc?.supports_chat ?? null,
          pricingInputPerM: matchedDisc?.pricing_input_per_m ?? null,
          pricingOutputPerM: matchedDisc?.pricing_output_per_m ?? null,
          inferenceProviders: matchedDisc?.inference_providers ?? [],
          ownedBy: matchedDisc?.owned_by ?? null,
          source,
        });
      };

      if (p.selected_model) pushSimple(p.selected_model, "selected");
      for (const mId of p.manual_models ?? []) pushSimple(mId, "manual");
      if (p.default_model) pushSimple(p.default_model, "default");

      if (disc && disc.models.length > 0) {
        for (const m of disc.models as DiscoveredModelInfo[]) {
          const key = `${p.id}::${m.id}`;
          if (seen.has(key)) continue;
          seen.add(key);
          rows.push({
            key,
            providerId: p.id,
            providerName: p.name,
            modelId: m.id,
            displayName: m.name || m.id,
            available,
            isDefault: m.id === p.default_model,
            local: p.local,
            contextLength: m.context_length ?? null,
            supportsVision: m.supports_vision ?? null,
            supportsTools: m.supports_tools ?? null,
            supportsStreaming: m.supports_streaming ?? null,
            supportsChat: m.supports_chat ?? null,
            pricingInputPerM: m.pricing_input_per_m ?? null,
            pricingOutputPerM: m.pricing_output_per_m ?? null,
            inferenceProviders: m.inference_providers ?? [],
            ownedBy: m.owned_by ?? null,
            source: "discovered",
          });
        }
      }
    }

    // Merge live `alpha serve` daemon routes (preserving real provider, availability,
    // auth status, and capability metadata for Antigravity, Kilo, Kimi, Kiro, OAuth, local).
    const rawRoutes = Array.isArray(daemonCatalog?.available_model_routes)
      ? (daemonCatalog.available_model_routes as Record<string, unknown>[])
      : [];
    for (const rec of rawRoutes) {
      if (!rec || typeof rec !== "object") continue;
      const modelId = String(rec.model ?? rec.id ?? "").trim();
      if (!modelId) continue;
      const providerName = String(rec.provider ?? rec.provider_id ?? "Shared Daemon").trim() || "Shared Daemon";
      const providerId = providerName.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "daemon";
      if (activeProvider !== "all" && providerId !== activeProvider && !providerName.toLowerCase().includes(activeProvider.toLowerCase())) {
        continue;
      }
      const key = `${providerId}::${modelId}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const method = String(rec.api_method ?? "").toLowerCase();
      const isCliAgent =
        method.includes("acp") ||
        method.includes("kiro") ||
        providerId.includes("kilo") ||
        providerId.includes("kimi") ||
        providerId.includes("kiro") ||
        providerId.includes("antigravity");
      rows.push({
        key,
        providerId,
        providerName,
        modelId,
        displayName: modelId.replace(/^(kilo|kimi|kiro|antigravity|grok-build):/, ""),
        available: rec.available !== false,
        isDefault: typeof rec.detail === "string" && rec.detail.toLowerCase().includes("default"),
        local: providerId === "ollama" || providerId === "lmstudio" || isCliAgent,
        contextLength:
          typeof rec.context_window === "number"
            ? rec.context_window
            : typeof rec.context_length === "number"
              ? rec.context_length
              : null,
        supportsVision: null,
        supportsTools: isCliAgent ? true : null,
        supportsStreaming: true,
        supportsChat: true,
        pricingInputPerM: null,
        pricingOutputPerM: null,
        inferenceProviders: typeof rec.detail === "string" && rec.detail ? [rec.detail] : [],
        ownedBy: String(rec.api_method ?? providerName),
        source: "discovered",
      });
    }

    // Fallback: flat `available_models` / `models` entries not already covered by structured routes.
    const rawCatalog = (daemonCatalog?.available_models ?? daemonCatalog?.models) as unknown;
    if (rawRoutes.length === 0 && Array.isArray(rawCatalog)) {
      for (const item of rawCatalog) {
        let modelId = "";
        let providerId = "daemon";
        let displayName = "";
        if (typeof item === "string") {
          modelId = item.trim();
          displayName = modelId;
        } else if (item && typeof item === "object") {
          const rec = item as Record<string, unknown>;
          modelId = String(rec.id ?? rec.model ?? "").trim();
          providerId = String(rec.provider ?? rec.provider_id ?? "daemon").trim() || "daemon";
          displayName = String(rec.name ?? rec.display_name ?? modelId).trim() || modelId;
        }
        if (!modelId) continue;
        if (activeProvider !== "all" && providerId !== activeProvider) continue;
        const key = `${providerId}::${modelId}`;
        if (seen.has(key)) continue;
        seen.add(key);
        rows.push({
          key,
          providerId,
          providerName: providerId === "daemon" ? "Shared Daemon" : providerId,
          modelId,
          displayName,
          available: true,
          isDefault: false,
          local: providerId === "ollama" || providerId === "lmstudio",
          contextLength: null,
          supportsVision: null,
          supportsTools: null,
          supportsStreaming: true,
          supportsChat: true,
          pricingInputPerM: null,
          pricingOutputPerM: null,
          inferenceProviders: [],
          ownedBy: providerId,
          source: "discovered",
        });
      }
    }
    return rows;
  }, [activeProvider, effectiveProviders, discoveryMap, daemonCatalog]);

  const modelRows = useMemo<ModelRowItem[]>(() => {
    let rows = allUnfilteredRows;
    if (visionOnly) {
      rows = rows.filter((r) => matchesVisionSupport(r.supportsVision, r.modelId));
    }
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    const tokens = q.split(/\s+/).filter(Boolean);
    return rows.filter((r) => {
      const cost = verifiedCostTag(r) ?? "";
      const hay = `${r.modelId} ${r.displayName} ${r.providerName} ${r.providerId} ${r.ownedBy ?? ""} ${cost} ${
        r.supportsVision ? "vision image multimodal" : ""
      } ${r.supportsTools ? "tools function" : ""} ${r.local ? "local offline" : ""}`.toLowerCase();
      return tokens.every((tok) => hay.includes(tok));
    });
  }, [allUnfilteredRows, query, visionOnly]);

  const favoriteSet = useMemo(() => new Set(favorites), [favorites]);

  const visibleFavorites = useMemo(() => {
    if (!persistGlobalHistory || query.trim() || activeProvider !== "all") return [];
    return modelRows.filter((r) => favoriteSet.has(r.key) && r.available).slice(0, 6);
  }, [persistGlobalHistory, query, activeProvider, modelRows, favoriteSet]);

  const visibleRecent = useMemo(() => {
    if (!persistGlobalHistory || query.trim() || activeProvider !== "all") return [];
    const availMap = new Set(
      effectiveProviders.filter((p) => p.configured || p.local).map((p) => p.id)
    );
    return recent.filter((r) => {
      if (!availMap.has(r.providerId)) return false;
      if (visionOnly && !matchesVisionSupport(null, r.model)) return false;
      return true;
    });
  }, [persistGlobalHistory, recent, effectiveProviders, query, activeProvider, visionOnly]);

  useEffect(() => {
    setActiveIndex(0);
  }, [activeProvider, query, visionOnly]);

  const virtualizer = useVirtualizer({
    count: modelRows.length,
    getScrollElement: () => listParentRef.current,
    estimateSize: () => 50,
    overscan: 8,
  });

  useEffect(() => {
    if (!open) return;
    const raf = window.requestAnimationFrame(() => virtualizer.measure());
    return () => window.cancelAnimationFrame(raf);
  }, [open, modelRows.length, activeProvider, virtualizer]);

  const handleToggleFavorite = useCallback(
    async (e: React.MouseEvent, row: ModelRowItem) => {
      e.stopPropagation();
      if (!persistGlobalHistory || !isTauriRuntime()) return;
      try {
        const updated = await alphaIpc.toggleFavoriteModel(row.providerId, row.modelId);
        setFavorites(updated.favorite_models ?? []);
      } catch {
        // leave current favorites intact
      }
    },
    [persistGlobalHistory]
  );

  const handleChoose = useCallback(
    (row: ModelRowItem) => {
      if (!row.available) return;
      if (persistGlobalHistory) {
        const updated = saveLocalRecentModel({
          providerId: row.providerId,
          providerName: row.providerName,
          model: row.modelId,
          usedAt: Date.now(),
        });
        setRecent(updated);
        if (isTauriRuntime()) {
          void alphaIpc.recordRecentModel(row.providerId, row.modelId).catch(() => {});
        }
      }
      onSelect({
        providerId: row.providerId,
        model: row.modelId,
        supportsVision: row.supportsVision,
      });
      onClose(true);
    },
    [onSelect, onClose, persistGlobalHistory]
  );

  const handleSearchKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (modelRows.length === 0) return;
      const next = Math.min(modelRows.length - 1, activeIndex + 1);
      setActiveIndex(next);
      setHoveredRow(modelRows[next] ?? null);
      virtualizer.scrollToIndex(next);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (modelRows.length === 0) return;
      const next = Math.max(0, activeIndex - 1);
      setActiveIndex(next);
      setHoveredRow(modelRows[next] ?? null);
      virtualizer.scrollToIndex(next);
    } else if (e.key === "Enter") {
      const target = modelRows[activeIndex];
      if (target && target.available) {
        e.preventDefault();
        handleChoose(target);
      }
    }
  };

  const inspected = hoveredRow ?? modelRows[activeIndex] ?? null;

  const handleSaveManualModel = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeProviderEntry || !manualModelDraft.trim() || savingManual) return;
    const mid = manualModelDraft.trim();
    if (visionOnly && !matchesVisionSupport(activeProviderEntry.capabilities.vision || null, mid)) {
      setManualError(
        `Model '${mid}' does not declare vision/image input capability. Select a vision-capable model or enable vision capability on the custom provider.`
      );
      return;
    }
    setSavingManual(true);
    setManualError(null);
    try {
      if (isTauriRuntime()) {
        const updatedRegistry = await alphaIpc.addManualProviderModel(activeProviderEntry.id, mid);
        setRegistry(updatedRegistry);
        if (persistGlobalHistory) {
          void alphaIpc.recordRecentModel(activeProviderEntry.id, mid).catch(() => {});
        }
      }
      if (persistGlobalHistory) {
        setRecent(
          saveLocalRecentModel({
            providerId: activeProviderEntry.id,
            providerName: activeProviderEntry.name,
            model: mid,
            usedAt: Date.now(),
          })
        );
      }
      setManualModelDraft("");
      onSelect({
        providerId: activeProviderEntry.id,
        model: mid,
        supportsVision: activeProviderEntry.capabilities.vision || null,
      });
      onClose(true);
    } catch (err) {
      setManualError(String(err));
    } finally {
      setSavingManual(false);
    }
  };

  return (
    <ContextualPopover
      open={open}
      anchorRef={anchorRef}
      width={width}
      maxHeight={maxHeight}
      align={align}
      placement={placement}
      label={title ?? (visionOnly ? "ALPHA VISION model selector" : "Model selector")}
      onClose={onClose}
    >
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-[var(--bg-surface)]" data-custom-nav="true">
        {/* Search Header (shrink-0, isolated from errors and results) */}
        <div className="flex shrink-0 items-center gap-2.5 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
          <Search className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
          <input
            ref={searchInputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleSearchKeyDown}
            placeholder={
              visionOnly
                ? "Search vision-capable models…"
                : "Search models, providers, capabilities…"
            }
            aria-label={visionOnly ? "Search vision models" : "Search models"}
            className="h-6 min-w-0 flex-1 bg-transparent text-[13px] leading-normal text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
          />
          {query && (
            <button
              type="button"
              onClick={() => setQuery("")}
              aria-label="Clear model search"
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
          {activeProviderEntry && (activeProviderEntry.configured || activeProviderEntry.local) && (
            <button
              type="button"
              disabled={discovering === activeProviderEntry.id}
              onClick={() => void discoverProvider(activeProviderEntry.id, true)}
              title="Refresh live catalog from /models"
              aria-label={`Refresh models for ${activeProviderEntry.name}`}
              className="inline-flex h-7 shrink-0 items-center gap-1.5 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 font-mono text-[10.5px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50 cursor-pointer"
            >
              <RefreshCw
                className={cn("h-3 w-3", discovering === activeProviderEntry.id && "animate-spin")}
                aria-hidden="true"
              />
              Retry
            </button>
          )}
        </div>

        {/* Active Model & Context Bar (shrink-0) */}
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1.5 text-[11px]">
          <div className="flex min-w-0 items-center gap-2">
            {visionOnly ? (
              <Eye className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
            ) : (
              <Cpu className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
            )}
            <span className="text-[var(--text-secondary)]">
              {title ? `${title}:` : visionOnly ? "Vision model:" : "Active:"}
            </span>
            <span className="truncate font-mono text-[var(--text-primary)]">
              {selectedModel
                ? `${selectedProviderId ? `${selectedProviderId} / ` : ""}${selectedModel}`
                : visionOnly
                  ? "Auto (first vision model)"
                  : "Config default"}
            </span>
          </div>
          {selectedModel && (
            <button
              type="button"
              onClick={() => {
                onSelect(null);
                onClose(true);
              }}
              className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] underline underline-offset-2 cursor-pointer"
            >
              Reset default
            </button>
          )}
        </div>

        {visionOnly && (
          <div className="shrink-0 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 font-mono text-[10px] text-[var(--text-secondary)]">
            Vision-capable models only · isolated from chat selection
          </div>
        )}

        {/* Dedicated Provider / Discovery Error Region (never overlaps search or model list) */}
        {activeProviderEntry &&
          ((!activeProviderEntry.configured && !activeProviderEntry.local) ||
            (activeDiscovery &&
              ((activeDiscovery.status_code && activeDiscovery.status_code >= 400) ||
                !activeDiscovery.reachable))) && (
            <div className="flex shrink-0 items-start justify-between gap-3 border-b border-[var(--error)]/40 bg-[var(--bg-canvas)] px-3 py-2 text-[11.5px]">
              <div className="min-w-0 flex-1 space-y-0.5">
                {!activeProviderEntry.configured && !activeProviderEntry.local ? (
                  <>
                    <div className="font-semibold text-[var(--text-primary)]">Not connected</div>
                    <p className="text-[11px] leading-snug text-[var(--text-secondary)]">
                      Add credentials for {activeProviderEntry.name} ({activeProviderEntry.env_var}) in Provider Management.
                    </p>
                  </>
                ) : activeDiscovery?.message ? (
                  (() => {
                    const clean = sanitizeDiscoveryError(activeDiscovery.message);
                    return (
                      <>
                        <div className="font-semibold text-[var(--error)]">{clean.headline}</div>
                        <p className="text-[11px] leading-snug text-[var(--text-secondary)]">{clean.detail}</p>
                      </>
                    );
                  })()
                ) : null}
              </div>
              {(activeProviderEntry.configured || activeProviderEntry.local) && (
                <button
                  type="button"
                  disabled={discovering === activeProviderEntry.id}
                  onClick={() => void discoverProvider(activeProviderEntry.id, true)}
                  className="shrink-0 rounded-[var(--radius-xs)] border border-[var(--border-strong)] bg-[var(--bg-surface)] px-2.5 py-1 font-mono text-[10.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50 cursor-pointer"
                >
                  Retry
                </button>
              )}
            </div>
          )}

        {/* Provider Rail + Independent Scrollable Model Results (strict flex/grid, no fixed overflow) */}
        <div
          className={cn(
            "grid min-h-0 flex-1 overflow-hidden bg-[var(--bg-surface)]",
            width >= 500 ? "sm:grid-cols-[172px_minmax(0,1fr)]" : "grid-cols-1"
          )}
        >
          {width >= 500 && (
            <div className="hidden min-h-0 border-r border-[var(--border-subtle)] bg-[var(--bg-muted)] sm:flex sm:flex-col overflow-hidden">
              <ProviderSelector
                providers={effectiveProviders}
                activeProviderId={activeProvider}
                onSelect={(id) => {
                  setActiveProvider(id);
                  setHoveredRow(null);
                }}
                countsByProvider={countsByProvider}
                layoutGroupId={`model-rail-${visionOnly ? "vision" : "chat"}`}
                className="flex-1"
              />
            </div>
          )}

          <div className="flex min-h-0 min-w-0 flex-col overflow-hidden bg-[var(--bg-surface)]">
            {/* Compact horizontal provider strip on narrow containers */}
            <div
              className={cn(
                "flex gap-1 overflow-x-auto border-b border-[var(--border-subtle)] px-2 py-1.5",
                width >= 500 && "sm:hidden"
              )}
            >
              <button
                type="button"
                onClick={() => setActiveProvider("all")}
                className={cn(
                  "shrink-0 rounded px-2 py-0.5 text-[11px] cursor-pointer",
                  activeProvider === "all"
                    ? "bg-[var(--bg-active)] text-[var(--text-primary)] font-medium"
                    : "text-[var(--text-secondary)]"
                )}
              >
                All ready
              </button>
              {effectiveProviders.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => setActiveProvider(p.id)}
                  className={cn(
                    "shrink-0 rounded px-2 py-0.5 text-[11px] cursor-pointer",
                    activeProvider === p.id
                      ? "bg-[var(--bg-active)] text-[var(--text-primary)] font-medium"
                      : "text-[var(--text-secondary)]"
                  )}
                >
                  {p.name}
                </button>
              ))}
            </div>

            <div
              ref={listParentRef}
              className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-1.5 py-1.5"
              role="listbox"
              aria-label={visionOnly ? "Available vision models" : "Available models"}
            >
              {/* Favorites */}
              {visibleFavorites.length > 0 && (
                <div className="mb-2 border-b border-[var(--border-subtle)] pb-1.5">
                  <p className="flex items-center gap-1 px-2 pb-1 font-mono text-[9.5px] uppercase tracking-[0.1em] text-[var(--text-tertiary)]">
                    <Star className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                    Favorites
                  </p>
                  {visibleFavorites.map((row) => (
                    <button
                      key={`fav-${row.key}`}
                      type="button"
                      onClick={() => handleChoose(row)}
                      className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer"
                    >
                      <span className="truncate font-mono text-[var(--text-primary)]">{row.modelId}</span>
                      <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
                        {row.providerName}
                      </span>
                    </button>
                  ))}
                </div>
              )}

              {/* Recents */}
              {visibleRecent.length > 0 && (
                <div className="mb-2 border-b border-[var(--border-subtle)] pb-1.5">
                  <p className="flex items-center gap-1 px-2 pb-1 font-mono text-[9.5px] uppercase tracking-[0.1em] text-[var(--text-tertiary)]">
                    <Clock className="h-2.5 w-2.5" aria-hidden="true" />
                    Recent
                  </p>
                  {visibleRecent.map((r) => (
                    <button
                      key={`rec-${r.providerId}-${r.model}`}
                      type="button"
                      onClick={() => {
                        onSelect({ providerId: r.providerId, model: r.model });
                        onClose(true);
                      }}
                      className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer"
                    >
                      <span className="truncate font-mono text-[var(--text-primary)]">{r.model}</span>
                      <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
                        {r.providerName}
                      </span>
                    </button>
                  ))}
                </div>
              )}

              {activeProviderEntry?.shadowed_builtin && (
                <div className="mx-1 mb-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-2 text-[11px] text-[var(--text-secondary)]">
                  Legacy custom config overrides built-in{" "}
                  <span className="font-mono text-[var(--text-primary)]">{activeProviderEntry.id}</span>. Check base URL and API key in Provider Management.
                </div>
              )}

              {loadingRegistry && effectiveProviders.length === 0 ? (
                <div className="px-3 py-8 text-center font-mono text-[11.5px] text-[var(--text-tertiary)]">
                  Loading provider registry…
                </div>
              ) : modelRows.length === 0 ? (
                <div className="px-3 py-8 text-center space-y-2">
                  <p className="text-[12.5px] text-[var(--text-secondary)]">
                    {isTauriRuntime()
                      ? query
                        ? `No models match “${query}”.`
                        : visionOnly
                          ? "No vision-capable models detected yet. Configure a vision provider or add a custom provider with vision enabled."
                          : "No ready providers yet. Add an API key or start Ollama locally."
                      : "Desktop bridge offline — launch inside Tauri to browse live models."}
                  </p>
                  {isTauriRuntime() && !query && (
                    <button
                      type="button"
                      onClick={() => {
                        onClose(false);
                        onOpenSettings();
                      }}
                      className="text-[12px] font-medium text-[var(--text-primary)] underline underline-offset-4 cursor-pointer"
                    >
                      Configure providers
                    </button>
                  )}
                </div>
              ) : (
                <div
                  style={{
                    height: `${virtualizer.getTotalSize()}px`,
                    width: "100%",
                    position: "relative",
                  }}
                >
                  {virtualizer.getVirtualItems().map((vi) => {
                    const row = modelRows[vi.index];
                    if (!row) return null;
                    const isSelected =
                      selectedModel === row.modelId &&
                      (!selectedProviderId || selectedProviderId === row.providerId);
                    const isHighlighted = vi.index === activeIndex;
                    const isFav = favoriteSet.has(row.key);
                    const ctx = formatContextK(row.contextLength);
                    const costTag = verifiedCostTag(row);
                    return (
                      <div
                        key={row.key}
                        style={{
                          position: "absolute",
                          top: 0,
                          left: 0,
                          width: "100%",
                          height: `${vi.size}px`,
                          transform: `translateY(${vi.start}px)`,
                        }}
                      >
                        <div
                          role="option"
                          aria-selected={isSelected}
                          aria-disabled={!row.available}
                          tabIndex={-1}
                          onMouseEnter={() => {
                            setActiveIndex(vi.index);
                            setHoveredRow(row);
                          }}
                          onClick={() => handleChoose(row)}
                          className={cn(
                            "flex h-[48px] w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 text-left transition-colors",
                            !row.available ? "opacity-45 cursor-not-allowed" : "cursor-pointer",
                            isSelected
                              ? "bg-[var(--bg-active)]"
                              : isHighlighted && row.available
                                ? "bg-[var(--bg-hover)]"
                                : ""
                          )}
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-1.5">
                              <span className="truncate font-mono text-[12px] font-medium text-[var(--text-primary)]">
                                {row.modelId}
                              </span>
                              {costTag && (
                                <span className="shrink-0 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] px-1 font-mono text-[9px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                                  {costTag}
                                </span>
                              )}
                              {row.source === "manual" && (
                                <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                                  manual
                                </span>
                              )}
                              {row.isDefault && row.source !== "selected" && (
                                <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                                  default
                                </span>
                              )}
                            </div>
                            <div className="flex items-center gap-1.5 font-mono text-[10px] text-[var(--text-tertiary)]">
                              <span className="truncate">{row.providerName}</span>
                              {ctx && <span>· {ctx}</span>}
                              {row.supportsTools && <span>· tools</span>}
                              {row.supportsVision && <span>· vision</span>}
                              {row.supportsStreaming && <span>· stream</span>}
                            </div>
                          </div>

                          <div className="flex shrink-0 items-center gap-1">
                            {persistGlobalHistory && row.available && (
                              <button
                                type="button"
                                aria-label={isFav ? `Remove ${row.modelId} from favorites` : `Favorite ${row.modelId}`}
                                aria-pressed={isFav}
                                onClick={(e) => void handleToggleFavorite(e, row)}
                                className={cn(
                                  "flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] hover:bg-[var(--bg-elevated)] cursor-pointer",
                                  isFav ? "text-[var(--text-primary)]" : "text-[var(--text-tertiary)] opacity-60 hover:opacity-100"
                                )}
                              >
                                <Star className={cn("h-3 w-3", isFav && "fill-current")} aria-hidden="true" />
                              </button>
                            )}
                            {isSelected && (
                              <Check className="h-3.5 w-3.5 shrink-0 text-[var(--text-primary)]" aria-hidden="true" />
                            )}
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Manual Exact Model ID Entry */}
        {activeProviderEntry && (
          <form
            onSubmit={(e) => void handleSaveManualModel(e)}
            className="flex flex-wrap items-center gap-1.5 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5"
          >
            <input
              type="text"
              value={manualModelDraft}
              onChange={(e) => setManualModelDraft(e.target.value)}
              placeholder={
                visionOnly
                  ? `Vision model ID for ${activeProviderEntry.id}…`
                  : `Manual model ID for ${activeProviderEntry.id}…`
              }
              aria-label={`Manual model ID for ${activeProviderEntry.name}`}
              className="h-6 min-w-0 flex-1 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-composer)] px-2 font-mono text-[11px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
            />
            <button
              type="submit"
              disabled={savingManual || !manualModelDraft.trim()}
              className="h-6 shrink-0 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-elevated)] px-2 font-mono text-[10.5px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-45 cursor-pointer"
            >
              {savingManual ? "Saving…" : "Use ID"}
            </button>
            {manualError && (
              <span className="w-full text-[10.5px] text-[var(--danger)]">{manualError}</span>
            )}
          </form>
        )}

        {/* Inspector Footer */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-3 py-2 text-[10.5px]">
          <div className="min-w-0 flex-1 truncate font-mono text-[var(--text-secondary)]">
            <AnimatePresence mode="wait" initial={false}>
              <motion.span
                key={inspected?.key ?? "empty"}
                initial={reduced ? false : { opacity: 0, y: 2 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reduced ? undefined : { opacity: 0, y: -2 }}
                transition={{ duration: 0.11, ease: ALPHA_EASE }}
                className="inline-flex items-center gap-2 truncate"
              >
                {discovering ? (
                  <span>Syncing {discovering} catalog…</span>
                ) : inspected ? (
                  <>
                    <span className="text-[var(--text-primary)]">{inspected.providerId}</span>
                    {formatContextK(inspected.contextLength) && (
                      <span>{formatContextK(inspected.contextLength)} ctx</span>
                    )}
                    {inspected.supportsStreaming && <span>stream</span>}
                    {inspected.supportsTools && <span>tools</span>}
                    {inspected.supportsVision && <span>vision</span>}
                    {inspected.pricingInputPerM != null && (
                      <span>
                        {inspected.pricingInputPerM === 0 && (inspected.pricingOutputPerM ?? 0) === 0
                          ? "free (verified)"
                          : inspected.pricingOutputPerM != null
                            ? `$${inspected.pricingInputPerM}/$${inspected.pricingOutputPerM} per 1M`
                            : `$${inspected.pricingInputPerM}/M in`}
                      </span>
                    )}
                  </>
                ) : (
                  <span>Arrows navigate · Enter selects · Esc closes</span>
                )}
              </motion.span>
            </AnimatePresence>
          </div>

          <button
            type="button"
            onClick={() => {
              onClose(false);
              onOpenSettings();
            }}
            className="inline-flex shrink-0 items-center gap-1 text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <span>Manage providers</span>
            <ArrowUpRight className="h-3 w-3" aria-hidden="true" />
          </button>
        </div>
      </div>
    </ContextualPopover>
  );
}
