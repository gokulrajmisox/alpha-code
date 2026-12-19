import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowUpRight,
  Check,
  Clock,
  Cpu,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  DiscoveredModelInfo,
  ModelDiscoveryResult,
  ProviderRegistryEntry,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { ContextualPopover } from "./ContextualPopover";
import { STUDIO_EASE } from "./motionTokens";
import { ProviderSelector } from "./ProviderSelector";

const RECENT_MODELS_KEY = "alpha-studio-recent-models-v1";
const MAX_RECENT = 5;

export interface RecentModelEntry {
  providerId: string;
  providerName: string;
  model: string;
  usedAt: number;
}

export interface ModelSelectorSelection {
  providerId: string;
  model: string;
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

function loadRecentModels(): RecentModelEntry[] {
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

function recordRecentModel(entry: RecentModelEntry): RecentModelEntry[] {
  const prev = loadRecentModels().filter(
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

function formatContextK(tokens: number | null): string | null {
  if (!tokens || tokens <= 0) return null;
  if (tokens >= 1_000_000) return `${(tokens / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
  return `${Math.round(tokens / 1000)}k`;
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
}

/**
 * Signature spatial Model Selector instrument.
 * Expands from the composer anchor button, pairs a live ProviderSelector rail
 * with a virtualized searchable model list, shows only real discovered/registry
 * metadata (never fabricated models or capabilities), and persists recents locally.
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
}: ModelSelectorProps) {
  const reduced = useReducedMotion();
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
  const [recent, setRecent] = useState<RecentModelEntry[]>(() => loadRecentModels());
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

  const loadRegistry = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setLoadingRegistry(true);
    try {
      const list = await alphaIpc.listProvidersRegistry();
      setRegistry(list);
    } catch {
      // Keep fallback honestly without inventing entries
    } finally {
      setLoadingRegistry(false);
    }
  }, []);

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
    setRecent(loadRecentModels());
    if (selectedProviderId) {
      setActiveProvider(selectedProviderId);
    } else {
      setActiveProvider("all");
    }
    void loadRegistry();
    const timer = window.setTimeout(() => searchInputRef.current?.focus({ preventScroll: true }), 20);
    return () => window.clearTimeout(timer);
  }, [open, selectedProviderId, loadRegistry]);

  // Discover live catalog when user selects a specific ready/local provider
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

  const modelRows = useMemo<ModelRowItem[]>(() => {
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

      // Always prioritize this provider's own saved selection, then manual IDs, then its default.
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

    const q = query.trim().toLowerCase();
    if (!q) return rows;
    const tokens = q.split(/\s+/).filter(Boolean);
    return rows.filter((r) => {
      const hay = `${r.modelId} ${r.displayName} ${r.providerName} ${r.providerId} ${r.ownedBy ?? ""} ${
        r.supportsVision ? "vision image multimodal" : ""
      } ${r.supportsTools ? "tools function" : ""} ${r.local ? "local offline" : ""}`.toLowerCase();
      return tokens.every((tok) => hay.includes(tok));
    });
  }, [activeProvider, effectiveProviders, discoveryMap, query]);

  useEffect(() => {
    setActiveIndex(0);
  }, [activeProvider, query]);

  const virtualizer = useVirtualizer({
    count: modelRows.length,
    getScrollElement: () => listParentRef.current,
    estimateSize: () => 48,
    overscan: 8,
  });

  useEffect(() => {
    if (!open) return;
    const raf = window.requestAnimationFrame(() => virtualizer.measure());
    return () => window.cancelAnimationFrame(raf);
  }, [open, modelRows.length, activeProvider, virtualizer]);

  const handleChoose = useCallback(
    (row: ModelRowItem) => {
      if (!row.available) return;
      const updated = recordRecentModel({
        providerId: row.providerId,
        providerName: row.providerName,
        model: row.modelId,
        usedAt: Date.now(),
      });
      setRecent(updated);
      onSelect({ providerId: row.providerId, model: row.modelId });
      onClose(true);
    },
    [onSelect, onClose]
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

  const visibleRecent = useMemo(() => {
    if (query.trim()) return [];
    const availMap = new Set(
      effectiveProviders.filter((p) => p.configured || p.local).map((p) => p.id)
    );
    return recent.filter((r) => availMap.has(r.providerId));
  }, [recent, effectiveProviders, query]);

  const handleSaveManualModel = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeProviderEntry || !manualModelDraft.trim() || savingManual) return;
    const mid = manualModelDraft.trim();
    setSavingManual(true);
    setManualError(null);
    try {
      if (isTauriRuntime()) {
        const updatedRegistry = await alphaIpc.addManualProviderModel(activeProviderEntry.id, mid);
        setRegistry(updatedRegistry);
      }
      const updatedRecent = recordRecentModel({
        providerId: activeProviderEntry.id,
        providerName: activeProviderEntry.name,
        model: mid,
        usedAt: Date.now(),
      });
      setRecent(updatedRecent);
      setManualModelDraft("");
      onSelect({ providerId: activeProviderEntry.id, model: mid });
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
      width={620}
      maxHeight={480}
      align={align}
      placement="top"
      label="Model selector"
      onClose={onClose}
    >
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden" data-custom-nav="true">
        {/* Top Studio Search Bar */}
        <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] px-3 py-2.5">
          <Search className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
          <input
            ref={searchInputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleSearchKeyDown}
            placeholder="Search models, providers, or capabilities (e.g. vision, tools, local)…"
            aria-label="Search models"
            className="min-w-0 flex-1 bg-transparent text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
          />
          {query && (
            <button
              type="button"
              onClick={() => setQuery("")}
              aria-label="Clear model search"
              className="rounded p-0.5 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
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
              className="inline-flex h-6 items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] px-2 font-mono text-[10px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-50 cursor-pointer"
            >
              <RefreshCw
                className={cn("h-2.5 w-2.5", discovering === activeProviderEntry.id && "animate-spin")}
                aria-hidden="true"
              />
              Sync
            </button>
          )}
        </div>

        {/* Selected & Recent Strip */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px]">
          <div className="flex min-w-0 items-center gap-2">
            <Cpu className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
            <span className="text-[var(--text-tertiary)]">Active:</span>
            <span className="truncate font-mono text-[var(--text-primary)]">
              {selectedModel ? `${selectedProviderId ? `${selectedProviderId} / ` : ""}${selectedModel}` : "CLI / config default"}
            </span>
          </div>
          {selectedModel && (
            <button
              type="button"
              onClick={() => {
                onSelect(null);
                onClose(true);
              }}
              className="font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] underline underline-offset-2 cursor-pointer"
            >
              Reset default
            </button>
          )}
        </div>

        {/* Dual-Column Instrument Body: Provider Rail + Virtualized Model List */}
        <div className="grid h-[310px] min-h-0 max-h-[310px] flex-1 grid-cols-1 grid-rows-[minmax(0,1fr)] sm:grid-cols-[172px_minmax(0,1fr)] overflow-hidden">
          <div className="hidden min-h-0 border-r border-[var(--border-subtle)] bg-[var(--bg-sidebar)] sm:flex sm:flex-col overflow-hidden">
            <ProviderSelector
              providers={effectiveProviders}
              activeProviderId={activeProvider}
              onSelect={(id) => {
                setActiveProvider(id);
                setHoveredRow(null);
              }}
              countsByProvider={countsByProvider}
              layoutGroupId="composer-provider-rail"
              className="flex-1"
            />
          </div>

          <div className="flex min-h-0 min-w-0 flex-col overflow-hidden">
            {/* Compact Mobile Provider Strip (< 640px) */}
            <div className="flex gap-1 overflow-x-auto border-b border-[var(--border-subtle)] px-2 py-1.5 sm:hidden">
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
              aria-label="Available models"
            >
              {/* Recently Used Models */}
              {visibleRecent.length > 0 && activeProvider === "all" && (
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

              {/* Shadowed legacy built-in provider warning */}
              {activeProviderEntry?.shadowed_builtin && (
                <div className="mx-1 mb-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 text-[11px] text-[var(--text-secondary)]">
                  Legacy custom config overrides built-in <span className="font-mono text-[var(--text-primary)]">{activeProviderEntry.id}</span>. Check its base URL and API key in Settings.
                </div>
              )}

              {/* Provider discovery status notice */}
              {activeProviderEntry && !activeProviderEntry.configured && !activeProviderEntry.local && (
                <div className="mx-1 mb-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[11.5px] text-[var(--text-secondary)]">
                  No key stored for <strong className="font-medium text-[var(--text-primary)]">{activeProviderEntry.name}</strong> ({activeProviderEntry.env_var}). Add one in Settings to enable live discovery and completion.
                </div>
              )}

              {activeDiscovery && activeDiscovery.status_code && activeDiscovery.status_code >= 400 && (
                <div className="mx-1 mb-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 text-[11.5px] text-[var(--text-secondary)]">
                  {activeDiscovery.message}
                </div>
              )}

              {activeDiscovery && !activeDiscovery.reachable && activeDiscovery.message && (
                <div className="mx-1 mb-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 text-[11.5px] text-[var(--text-secondary)]">
                  {activeDiscovery.message}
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
                    const ctx = formatContextK(row.contextLength);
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
                        <button
                          type="button"
                          role="option"
                          aria-selected={isSelected}
                          disabled={!row.available}
                          onMouseEnter={() => {
                            setActiveIndex(vi.index);
                            setHoveredRow(row);
                          }}
                          onClick={() => handleChoose(row)}
                          className={cn(
                            "flex h-[46px] w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 text-left transition-colors",
                            !row.available
                              ? "opacity-45 cursor-not-allowed"
                              : "cursor-pointer",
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
                              {row.source === "manual" && (
                                <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                                  manual
                                </span>
                              )}
                              {row.source === "selected" && (
                                <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                                  saved
                                </span>
                              )}
                              {row.isDefault && row.source !== "selected" && (
                                <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                                  default
                                </span>
                              )}
                              {row.supportsChat === false && (
                                <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                                  non-chat
                                </span>
                              )}
                            </div>
                            <div className="flex items-center gap-2 font-mono text-[10px] text-[var(--text-tertiary)]">
                              <span className="truncate">{row.providerName}</span>
                              {ctx && <span>· {ctx}</span>}
                              {row.supportsTools && <span>· tools</span>}
                              {row.supportsVision && <span>· vision</span>}
                              {row.local && <span>· local</span>}
                            </div>
                          </div>
                          {isSelected && (
                            <Check className="h-3.5 w-3.5 shrink-0 text-[var(--text-primary)]" aria-hidden="true" />
                          )}
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Manual Exact Model ID Entry (when scoped to a single provider) */}
        {activeProviderEntry && (
          <form
            onSubmit={(e) => void handleSaveManualModel(e)}
            className="flex flex-wrap items-center gap-1.5 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5"
          >
            <input
              type="text"
              value={manualModelDraft}
              onChange={(e) => setManualModelDraft(e.target.value)}
              placeholder={`Manual model ID for ${activeProviderEntry.id}…`}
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

        {/* Hover / Focused Metadata Inspector Footer */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-3 py-2 text-[10.5px]">
          <div className="min-w-0 flex-1 truncate font-mono text-[var(--text-secondary)]">
            <AnimatePresence mode="wait" initial={false}>
              <motion.span
                key={inspected?.key ?? "empty"}
                initial={reduced ? false : { opacity: 0, y: 2 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reduced ? undefined : { opacity: 0, y: -2 }}
                transition={{ duration: 0.11, ease: STUDIO_EASE }}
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
                      <span>${inspected.pricingInputPerM}/M in</span>
                    )}
                    {inspected.inferenceProviders.length > 0 && (
                      <span>via {inspected.inferenceProviders.slice(0, 2).join(", ")}</span>
                    )}
                  </>
                ) : (
                  <span>Arrow keys navigate · Enter selects · Esc closes</span>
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
