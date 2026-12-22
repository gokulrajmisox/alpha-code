import { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, Cpu, Loader2, RefreshCw, Search, Settings, Terminal } from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { DiscoveredCliModel, VisionProviderOption } from "../../lib/types";
import { cn } from "../../lib/utils";
import { ModelSelector } from "../model-selector";
import { ContextualPopover } from "../studio/ContextualPopover";

interface ProviderSelectorProps {
  selectedProviderId: string | null;
  selectedModel: string | null;
  onSelect: (providerId: string | null, modelId: string | null) => Promise<void> | void;
  onOpenSettings: () => void;
}

/**
 * Compact unified Provider + CLI selector for Alpha Vision 2.0.
 * - Unifies locally installed coding-agent CLIs (no API key needed: Antigravity,
 *   Copilot, Kilo Code, Kimi Code, Kiro CLI, OpenCode, etc.) with local Ollama/LM Studio
 *   and API providers.
 * - Discovers real ACP models on demand — zero hardcoded fake model catalogues.
 * - Delegates API/local model browsing to the existing full two-column `ModelSelector`.
 */
export function ProviderSelector({
  selectedProviderId,
  selectedModel,
  onSelect,
  onOpenSettings,
}: ProviderSelectorProps) {
  const [open, setOpen] = useState(false);
  const [apiPickerOpen, setApiPickerOpen] = useState(false);
  const [tab, setTab] = useState<"cli" | "api">("cli");
  const [search, setSearch] = useState("");
  const [providers, setProviders] = useState<VisionProviderOption[]>([]);
  const [loading, setLoading] = useState(false);
  const [expandedCli, setExpandedCli] = useState<string | null>(null);
  const [cliModels, setCliModels] = useState<Record<string, DiscoveredCliModel[]>>({});
  const [cliBusy, setCliBusy] = useState<string | null>(null);
  const [cliErrors, setCliErrors] = useState<Record<string, string>>({});

  const triggerRef = useRef<HTMLButtonElement | null>(null);

  const loadProviders = async () => {
    if (!isTauriRuntime()) return;
    setLoading(true);
    try {
      const list = await alphaIpc.vision2ListProviders();
      setProviders(list);
    } catch {
      // keep existing state
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      void loadProviders();
    }
  }, [open]);

  const cliProviders = useMemo(() => {
    const q = search.trim().toLowerCase();
    return providers
      .filter((p) => p.kind === "cli")
      .filter((p) => {
        if (!q) return true;
        if (
          p.display_name.toLowerCase().includes(q) ||
          p.id.toLowerCase().includes(q) ||
          p.protocol.toLowerCase().includes(q)
        ) {
          return true;
        }
        const discovered = cliModels[p.id];
        return Boolean(
          discovered?.some(
            (m) => m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)
          )
        );
      })
      .sort((a, b) => Number(b.available) - Number(a.available) || a.tier.localeCompare(b.tier));
  }, [providers, search, cliModels]);

  const apiProviders = useMemo(() => {
    const q = search.trim().toLowerCase();
    return providers
      .filter((p) => p.kind !== "cli")
      .filter(
        (p) =>
          !q ||
          p.display_name.toLowerCase().includes(q) ||
          p.id.toLowerCase().includes(q)
      )
      .sort((a, b) => Number(b.available) - Number(a.available));
  }, [providers, search]);

  const discoverModels = async (opt: VisionProviderOption) => {
    const runtimeId = opt.id.replace(/^cli:/, "");
    setExpandedCli(opt.id);
    if (cliModels[opt.id]?.length || !opt.supports_model_discovery) return;
    setCliBusy(opt.id);
    setCliErrors((prev) => ({ ...prev, [opt.id]: "" }));
    try {
      const res = await alphaIpc.vision2DiscoverCliModels(runtimeId);
      if (res.ok) {
        setCliModels((prev) => ({ ...prev, [opt.id]: res.models }));
      } else if (res.error) {
        setCliErrors((prev) => ({ ...prev, [opt.id]: res.error! }));
      }
    } catch (err) {
      setCliErrors((prev) => ({ ...prev, [opt.id]: String(err) }));
    } finally {
      setCliBusy(null);
    }
  };

  const activeLabel = useMemo(() => {
    if (!selectedProviderId) return "Choose model";
    const match = providers.find((p) => p.id === selectedProviderId);
    const provName = match
      ? match.display_name
      : selectedProviderId.startsWith("cli:")
        ? selectedProviderId.slice(4)
        : selectedProviderId;
    if (selectedModel && selectedModel !== "default") {
      return `${provName} · ${selectedModel}`;
    }
    return provName;
  }, [providers, selectedModel, selectedProviderId]);

  const isCliActive = Boolean(selectedProviderId?.startsWith("cli:"));

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        onClick={() => {
          setApiPickerOpen(false);
          setOpen((v) => !v);
        }}
        aria-label="Select Alpha Vision provider and model"
        aria-expanded={open}
        className="inline-flex h-8 max-w-[230px] items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-canvas)] px-3 text-[11.5px] font-medium text-[var(--text-primary)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)] transition-colors cursor-pointer"
      >
        {isCliActive ? (
          <Terminal className="h-3 w-3 shrink-0 text-[#2563EB]" />
        ) : (
          <Cpu className="h-3 w-3 shrink-0 text-[var(--text-secondary)]" />
        )}
        <span className="truncate">{activeLabel}</span>
        <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" />
      </button>

      <ContextualPopover
        open={open}
        anchorRef={triggerRef}
        width={380}
        maxHeight={420}
        placement="top"
        align="left"
        label="Alpha Vision provider and model selector"
        onClose={() => setOpen(false)}
      >
        <div className="flex flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
          {/* Minimal segmented switcher */}
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
            <div className="flex items-center gap-1 rounded-md bg-[var(--bg-canvas)] p-0.5">
              <button
                type="button"
                onClick={() => setTab("cli")}
                className={cn(
                  "rounded px-2.5 py-1 text-[11px] font-medium cursor-pointer transition-colors",
                  tab === "cli"
                    ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                CLI Agents
              </button>
              <button
                type="button"
                onClick={() => setTab("api")}
                className={cn(
                  "rounded px-2.5 py-1 text-[11px] font-medium cursor-pointer transition-colors",
                  tab === "api"
                    ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                Local &amp; API
              </button>
            </div>
            <button
              type="button"
              onClick={() => void loadProviders()}
              title="Refresh providers"
              aria-label="Refresh providers"
              className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <RefreshCw className={cn("h-3.5 w-3.5", loading && "animate-spin")} />
            </button>
          </div>

          <div className="border-b border-[var(--border-subtle)] px-3 py-1.5">
            <div className="relative">
              <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-tertiary)]" />
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={tab === "cli" ? "Filter installed CLIs…" : "Filter providers…"}
                className="h-7 w-full rounded bg-[var(--bg-canvas)] pl-7 pr-2 text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:outline-none focus:ring-1 focus:ring-[#2563EB]/40"
              />
            </div>
          </div>

          <div className="max-h-[280px] overflow-y-auto p-1.5">
            {!isTauriRuntime() ? (
              <p className="px-3 py-6 text-center text-[11.5px] text-[var(--text-tertiary)]">
                Launch the desktop app to discover installed CLIs and live models.
              </p>
            ) : tab === "cli" ? (
              <div className="space-y-0.5">
                {cliProviders.map((opt) => {
                  const selected = selectedProviderId === opt.id;
                  const discoveredAll = cliModels[opt.id] ?? [];
                  const q = search.trim().toLowerCase();
                  const discovered = q
                    ? discoveredAll.filter(
                        (m) => m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)
                      )
                    : discoveredAll;
                  const busy = cliBusy === opt.id;
                  const err = cliErrors[opt.id];
                  return (
                    <div key={opt.id} className="rounded-md border border-transparent hover:border-[var(--border-subtle)]">
                      <div className="flex items-center justify-between gap-2 px-2.5 py-2">
                        <button
                          type="button"
                          disabled={!opt.available}
                          onClick={() => {
                            void onSelect(opt.id, "default");
                            setOpen(false);
                          }}
                          className="min-w-0 flex-1 text-left cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
                          title={opt.executable_path || opt.install_hint}
                        >
                          <div className="flex items-center gap-1.5">
                            <span
                              className="h-1.5 w-1.5 shrink-0 rounded-full"
                              style={{
                                backgroundColor: opt.available ? "#157A3D" : opt.installed ? "#A65B00" : "#C9C9C7",
                              }}
                            />
                            <span className="truncate text-[12px] font-medium text-[var(--text-primary)]">
                              {opt.display_name}
                            </span>
                            {selected && <Check className="h-3 w-3 shrink-0 text-[#2563EB]" />}
                          </div>
                          <p className="mt-0.5 truncate pl-3 text-[10.5px] text-[var(--text-tertiary)]">
                            {opt.status_label}
                          </p>
                        </button>
                        {opt.available && opt.supports_model_discovery && (
                          <button
                            type="button"
                            onClick={() => void discoverModels(opt)}
                            className="shrink-0 rounded px-2 py-0.5 text-[10.5px] text-[#2563EB] hover:bg-[#2563EB]/10 cursor-pointer"
                          >
                            {busy ? <Loader2 className="h-3 w-3 animate-spin" /> : "Models"}
                          </button>
                        )}
                      </div>
                      {expandedCli === opt.id && (
                        <div className="border-t border-[var(--border-subtle)] px-2.5 py-1.5">
                          {busy ? (
                            <p className="text-[10.5px] text-[var(--text-tertiary)]">Discovering live models…</p>
                          ) : err ? (
                            <p className="text-[10.5px] text-[#DC2626]">{err}</p>
                          ) : discoveredAll.length === 0 ? (
                            <p className="text-[10.5px] text-[var(--text-tertiary)]">
                              Uses CLI default model.
                            </p>
                          ) : discovered.length === 0 ? (
                            <p className="text-[10.5px] text-[var(--text-tertiary)]">
                              No models match &ldquo;{search.trim()}&rdquo;.
                            </p>
                          ) : (
                            <div className="max-h-[180px] space-y-0.5 overflow-y-auto pr-0.5">
                              {discoveredAll.length > 20 && (
                                <p className="px-2 pb-1 text-[9.5px] text-[var(--text-tertiary)]">
                                  Showing {discovered.length} of {discoveredAll.length} models
                                </p>
                              )}
                              {discovered.map((m) => (
                                <button
                                  key={m.id}
                                  type="button"
                                  onClick={() => {
                                    void onSelect(opt.id, m.id);
                                    setOpen(false);
                                  }}
                                  className={cn(
                                    "flex w-full items-center justify-between rounded px-2 py-1 text-left text-[11px] hover:bg-[var(--bg-hover)] cursor-pointer",
                                    selected && selectedModel === m.id && "bg-[#2563EB]/10 text-[#2563EB]"
                                  )}
                                >
                                  <span className="truncate font-mono">{m.name || m.id}</span>
                                  {m.is_default && (
                                    <span className="text-[9.5px] text-[var(--text-tertiary)]">default</span>
                                  )}
                                </button>
                              ))}
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="space-y-1">
                <button
                  type="button"
                  onClick={() => {
                    setOpen(false);
                    setApiPickerOpen(true);
                  }}
                  className="mb-1 flex w-full items-center justify-between rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11.5px] font-medium text-[var(--text-primary)] hover:border-[#2563EB] cursor-pointer"
                >
                  <span>Browse all local &amp; API models…</span>
                  <ChevronDown className="h-3.5 w-3.5 -rotate-90 text-[var(--text-tertiary)]" />
                </button>
                {apiProviders.map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    disabled={!opt.available}
                    onClick={() => {
                      void onSelect(opt.id, opt.default_model ?? null);
                      setOpen(false);
                    }}
                    className="flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left hover:bg-[var(--bg-hover)] cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: opt.available ? "#157A3D" : "#C9C9C7" }}
                        />
                        <span className="truncate text-[12px] font-medium">{opt.display_name}</span>
                      </div>
                      <p className="pl-3 text-[10.5px] text-[var(--text-tertiary)]">{opt.status_label}</p>
                    </div>
                    {selectedProviderId === opt.id && (
                      <Check className="h-3.5 w-3.5 shrink-0 text-[#2563EB]" />
                    )}
                  </button>
                ))}
              </div>
            )}
          </div>

          <div className="flex items-center justify-between border-t border-[var(--border-subtle)] px-3 py-2 text-[11px]">
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onOpenSettings();
              }}
              className="inline-flex items-center gap-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <Settings className="h-3 w-3" />
              Manage providers
            </button>
            <button
              type="button"
              onClick={() => {
                void onSelect(null, null);
                setOpen(false);
              }}
              className="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              Reset
            </button>
          </div>
        </div>
      </ContextualPopover>

      <ModelSelector
        open={apiPickerOpen}
        anchorRef={triggerRef}
        selectedProviderId={selectedProviderId && !selectedProviderId.startsWith("cli:") ? selectedProviderId : null}
        selectedModel={selectedModel ?? ""}
        title="Alpha Vision model"
        visionOnly={false}
        persistGlobalHistory={false}
        placement="auto"
        align="left"
        width={620}
        maxHeight={460}
        onSelect={(sel) => {
          if (!sel) {
            void onSelect(null, null);
            return;
          }
          void onSelect(sel.providerId, sel.model);
        }}
        onClose={() => setApiPickerOpen(false)}
        onOpenSettings={() => {
          setApiPickerOpen(false);
          onOpenSettings();
        }}
      />
    </>
  );
}
