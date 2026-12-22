import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Check,
  Coins,
  Cpu,
  ExternalLink,
  FolderCog,
  Gamepad2,
  KeyRound,
  Keyboard,
  Palette,
  RefreshCw,
  RotateCcw,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { ExternalAgentsSection } from "../components/settings/ExternalAgentsSection";
import {
  SharedConfigParityCard,
  SkillsAndLoginParityCard,
} from "../components/settings/ParitySettingsSections";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout, type DesktopSettingsTab } from "../lib/layout-store";
import { useTheme, type PaletteTokens } from "../lib/theme";
import { cn } from "../lib/utils";

const TABS: { id: DesktopSettingsTab; label: string; icon: React.ReactNode }[] = [
  { id: "appearance", label: "Appearance", icon: <Palette className="h-3.5 w-3.5" /> },
  { id: "models", label: "Models & CLI", icon: <Cpu className="h-3.5 w-3.5" /> },
  { id: "credits", label: "Credits & Usage", icon: <Coins className="h-3.5 w-3.5" /> },
  { id: "workspace", label: "Workspace & MCP", icon: <FolderCog className="h-3.5 w-3.5" /> },
  { id: "shortcuts", label: "Desktop & Keys", icon: <Keyboard className="h-3.5 w-3.5" /> },
];

const COLOR_FIELDS: { key: keyof PaletteTokens; label: string }[] = [
  { key: "bgCanvas", label: "Canvas Background" },
  { key: "surface", label: "Panel Surface" },
  { key: "surfaceMuted", label: "Muted Surface" },
  { key: "textPrimary", label: "Primary Text" },
  { key: "textSecondary", label: "Secondary Text" },
  { key: "accent", label: "Accent Color" },
  { key: "border", label: "Grid & Border" },
  { key: "inverseSurface", label: "Inverse Surface" },
  { key: "inverseText", label: "Inverse Text" },
];

const SHORTCUTS = [
  { keys: "Ctrl + K", desc: "Open Command Palette" },
  { keys: "Ctrl + B", desc: "Toggle Workspace Sidebar" },
  { keys: "Ctrl + I", desc: "Toggle Contextual Inspector Panel" },
  { keys: "Ctrl + N", desc: "Create New Session" },
  { keys: "Ctrl + ,", desc: "Open Settings" },
  { keys: "Enter", desc: "Start Prompt / Send Message" },
  { keys: "Shift + Enter", desc: "Insert Newline in Composer" },
  { keys: "Escape", desc: "Close Active Modal, Drawer, or Popover" },
];

export function SettingsModal() {
  const {
    settingsOpen,
    closeSettings,
    settingsTab,
    setSettingsTab,
    arcadeEnabled,
    setArcadeEnabled,
    swappedSides,
    toggleSwappedSides,
    resetLayout,
  } = useLayout();
  const { presets, presetId, palette, isCustomPalette, applyPreset, updatePalette, resetPalette } =
    useTheme();
  const { settings, refreshSettings, pushToast, projects, activeProjectId } = useAppStore();
  const daemon = useDaemonStore();
  const reduced = useReducedMotion();

  const [keyDrafts, setKeyDrafts] = useState<Record<string, string>>({});
  const [mcpName, setMcpName] = useState("");
  const [mcpTarget, setMcpTarget] = useState("");
  const [customName, setCustomName] = useState("");
  const [customUrl, setCustomUrl] = useState("");
  const [customModel, setCustomModel] = useState("");
  const [customContext, setCustomContext] = useState("128000");
  const [probingId, setProbingId] = useState<string | null>(null);
  const [cliBusy, setCliBusy] = useState<string | null>(null);

  const activeProject = projects.find((p) => p.id === activeProjectId) ?? null;

  const refreshCliStatusRef = useRef(daemon.refreshCliStatus);
  refreshCliStatusRef.current = daemon.refreshCliStatus;

  useEffect(() => {
    if (settingsOpen && settingsTab === "models" && isTauriRuntime()) {
      void refreshCliStatusRef.current();
    }
  }, [settingsOpen, settingsTab]);

  const CLI_TITLES: Record<"openai" | "antigravity" | "claude" | "copilot", [string, string]> = {
    openai: ["ChatGPT CLI", "openai / codex OAuth"],
    antigravity: ["Antigravity CLI", "agy ACP"],
    claude: ["Claude CLI", "claude OAuth"],
    copilot: ["GitHub Copilot", "copilot device auth"],
  };

  const handleConnectCli = async (
    providerId: "openai" | "antigravity" | "claude" | "copilot"
  ) => {
    setCliBusy(providerId);
    try {
      const res = await daemon.connectProviderCli(providerId, activeProject?.path ?? null);
      pushToast({
        tone: res.ok ? "success" : "warning",
        title: CLI_TITLES[providerId][0],
        description: res.message,
      });
    } finally {
      setCliBusy(null);
    }
  };

  const handleCliLogin = async (
    providerId: "openai" | "antigravity" | "claude" | "copilot"
  ) => {
    try {
      const msg = await alphaIpc.launchProviderLogin(providerId);
      pushToast({ tone: "info", title: "Login flow launched", description: msg });
    } catch (err) {
      pushToast({ tone: "error", title: "Login launch failed", description: String(err) });
    }
  };

  const handleAddCustomProvider = async () => {
    const cleanName = customName.trim();
    const cleanUrl = customUrl.trim();
    const cleanModel = customModel.trim();
    if (!cleanName || !cleanUrl || !cleanModel) return;
    const id = cleanName.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
    try {
      await alphaIpc.saveCustomProvider({
        id: id || `custom-${Date.now().toString(36)}`,
        name: cleanName,
        base_url: cleanUrl,
        protocol: "openai_compatible",
        env_var: `ALPHA_CUSTOM_${(id || "CUSTOM").toUpperCase().replace(/-/g, "_")}_API_KEY`,
        default_model: cleanModel,
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: true,
        context_window: Number(customContext) || 128000,
        output_limit: 8192,
        local: cleanUrl.includes("localhost") || cleanUrl.includes("127.0.0.1"),
      });
      setCustomName("");
      setCustomUrl("");
      setCustomModel("");
      await refreshSettings();
      pushToast({ tone: "success", title: `Added provider ${cleanName}` });
    } catch (err) {
      pushToast({ tone: "error", title: "Add provider failed", description: String(err) });
    }
  };

  const handleProbeAndDiscover = async (providerId: string) => {
    setProbingId(providerId);
    try {
      const [probe, disc] = await Promise.all([
        alphaIpc.probeProviderEndpoint(providerId).catch((e) => ({ reachable: false, detail: String(e) })),
        alphaIpc.discoverProviderModels(providerId).catch(() => null),
      ]);
      const count = disc?.models?.length ?? 0;
      pushToast({
        tone: probe.reachable ? "success" : "info",
        title: `${providerId}: ${probe.reachable ? "Reachable" : "Check endpoint/key"}`,
        description:
          count > 0
            ? `Discovered ${count} live models.`
            : (probe as { detail?: string }).detail || "Probe completed.",
      });
      await refreshSettings();
    } finally {
      setProbingId(null);
    }
  };

  const handleSaveKey = async (providerId: string) => {
    const val = (keyDrafts[providerId] ?? "").trim();
    if (!val) return;
    try {
      await alphaIpc.saveProviderKey(providerId, val);
      setKeyDrafts((prev) => ({ ...prev, [providerId]: "" }));
      await refreshSettings();
      await alphaIpc.daemonNotifyAuthChanged(providerId);
      pushToast({ tone: "success", title: `Saved key for ${providerId}` });
    } catch (err) {
      pushToast({ tone: "error", title: "Save key failed", description: String(err) });
    }
  };

  const handleRemoveKey = async (providerId: string) => {
    try {
      await alphaIpc.removeProviderKey(providerId);
      await refreshSettings();
      await alphaIpc.daemonNotifyAuthChanged(providerId);
      pushToast({ tone: "success", title: `Removed key for ${providerId}` });
    } catch (err) {
      pushToast({ tone: "error", title: "Remove failed", description: String(err) });
    }
  };

  const handleAddMcp = async () => {
    if (!mcpName.trim() || !mcpTarget.trim()) return;
    try {
      await alphaIpc.addMcpServer(mcpName.trim(), "stdio", mcpTarget.trim());
      setMcpName("");
      setMcpTarget("");
      await refreshSettings();
      pushToast({ tone: "success", title: "Added MCP server" });
    } catch (err) {
      pushToast({ tone: "error", title: "MCP add failed", description: String(err) });
    }
  };

  return (
    <AnimatePresence>
      {settingsOpen && (
        <motion.div
          initial={reduced ? false : { opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={reduced ? undefined : { opacity: 0 }}
          transition={{ duration: 0.14 }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) closeSettings();
          }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label="Alpha Desktop Settings"
            initial={reduced ? false : { opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, y: 6 }}
            transition={{ duration: 0.16, ease: [0.2, 0.8, 0.2, 1] }}
            className="swiss-popover flex h-[min(740px,88vh)] w-full max-w-[960px] overflow-hidden"
          >
            {/* Left Settings Rail */}
            <nav className="flex w-[208px] shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
              <div className="mb-4 border-b border-[var(--border-subtle)] px-2 pb-3">
                <div className="type-eyebrow">Preferences</div>
                <div className="mt-1 text-[16px] font-bold tracking-[-0.02em] text-[var(--text-primary)]">
                  Settings
                </div>
              </div>
              <div className="space-y-0.5">
                {TABS.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => setSettingsTab(t.id)}
                    className={cn(
                      "flex w-full items-center gap-2.5 border-l-2 px-2.5 py-2 text-left text-[12.5px] transition-colors cursor-pointer",
                      settingsTab === t.id
                        ? "border-[var(--accent)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                        : "border-transparent font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    {t.icon}
                    <span>{t.label}</span>
                  </button>
                ))}
              </div>
            </nav>

            {/* Right Content Area */}
            <div className="flex min-w-0 flex-1 flex-col bg-[var(--bg-surface)]">
              <div className="flex h-12 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-5">
                <h2 className="type-section">
                  {TABS.find((t) => t.id === settingsTab)?.label}
                </h2>
                <button
                  type="button"
                  onClick={closeSettings}
                  title="Close settings"
                  aria-label="Close settings"
                  className="btn-tertiary btn-icon"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              <div className="flex-1 space-y-6 overflow-y-auto p-5">
                {settingsTab === "appearance" && (
                  <>
                    {/* Palette Presets */}
                    <div>
                      <div className="mb-2.5 flex items-center justify-between">
                        <span className="type-eyebrow">Color Palettes</span>
                        <button
                          type="button"
                          onClick={resetPalette}
                          className="btn-secondary btn-sm"
                        >
                          <RotateCcw className="h-3 w-3" /> Reset Cobalt Default
                        </button>
                      </div>
                      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                        {presets.map((p) => {
                          const active = presetId === p.id && !isCustomPalette;
                          return (
                            <button
                              key={p.id}
                              type="button"
                              onClick={() => applyPreset(p.id)}
                              className={cn(
                                "border p-3 text-left transition-colors cursor-pointer",
                                active
                                  ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                                  : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]"
                              )}
                            >
                              <div className="mb-2 flex items-center justify-between">
                                <div className="flex gap-1.5">
                                  {[
                                    p.tokens.bgCanvas,
                                    p.tokens.surface,
                                    p.tokens.textPrimary,
                                    p.tokens.accent,
                                  ].map((c, i) => (
                                    <span
                                      key={i}
                                      className="h-3.5 w-3.5 border border-black/20"
                                      style={{ backgroundColor: c }}
                                    />
                                  ))}
                                </div>
                                {active && <Check className="h-3.5 w-3.5 text-[var(--accent)]" />}
                              </div>
                              <div className="text-[13px] font-semibold text-[var(--text-primary)]">
                                {p.name}
                              </div>
                              <div className="mt-0.5 text-[11.5px] leading-snug text-[var(--text-secondary)]">
                                {p.description}
                              </div>
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {/* Custom Palette Color Tokens */}
                    <div>
                      <div className="type-eyebrow mb-2.5">Custom Palette</div>
                      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                        {COLOR_FIELDS.map(({ key, label }) => {
                          const val = String(palette[key]);
                          return (
                            <label
                              key={key}
                              className="flex items-center justify-between gap-2 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2"
                            >
                              <div className="min-w-0">
                                <div className="truncate text-[11.5px] font-medium text-[var(--text-primary)]">
                                  {label}
                                </div>
                                <div className="font-mono text-[10px] text-[var(--text-secondary)]">
                                  {val}
                                </div>
                              </div>
                              <input
                                type="color"
                                value={/^#[0-9a-fA-F]{6}$/.test(val) ? val : "#3D4FE0"}
                                onChange={(e) => updatePalette({ [key]: e.target.value })}
                                className="h-6 w-8 cursor-pointer border border-[var(--border-subtle)] bg-transparent p-0"
                              />
                            </label>
                          );
                        })}
                      </div>
                    </div>

                    {/* Grid Lines & Corner Radius */}
                    <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                      <label className="flex items-center justify-between border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2.5 cursor-pointer">
                        <div>
                          <div className="text-[12.5px] font-medium text-[var(--text-primary)]">
                            Architectural Grid Lines
                          </div>
                          <div className="text-[11px] text-[var(--text-secondary)]">
                            Vertical column guides across the canvas
                          </div>
                        </div>
                        <input
                          type="checkbox"
                          checked={palette.gridLines}
                          onChange={(e) => updatePalette({ gridLines: e.target.checked })}
                          className="h-4 w-4 accent-[var(--accent)]"
                        />
                      </label>

                      <label className="space-y-1.5 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2.5">
                        <div className="flex justify-between text-[12px] font-medium">
                          <span>Corner Radius</span>
                          <span className="font-mono text-[var(--text-secondary)]">
                            {palette.borderRadius}px
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0}
                          max={8}
                          step={1}
                          value={palette.borderRadius}
                          onChange={(e) => updatePalette({ borderRadius: Number(e.target.value) })}
                          className="w-full accent-[var(--accent)]"
                        />
                      </label>
                    </div>
                  </>
                )}

                {settingsTab === "models" && (
                  <div className="space-y-6">
                    {/* Compact CLI Connections Section: ChatGPT CLI + Antigravity CLI */}
                    <div>
                      <div className="mb-2.5 flex items-center justify-between">
                        <span className="type-eyebrow">CLI Connections (Shared Alpha Engine)</span>
                        {isTauriRuntime() && (
                          <button
                            type="button"
                            onClick={() => void daemon.refreshCliStatus()}
                            className="btn-secondary btn-sm"
                          >
                            <RefreshCw className="h-3 w-3" /> Refresh
                          </button>
                        )}
                      </div>

                      {!isTauriRuntime() ? (
                        <div className="border border-dashed border-[var(--border-subtle)] p-3 text-[12px] text-[var(--text-secondary)]">
                          Launch the native desktop app to inspect ChatGPT CLI, Antigravity CLI, Claude CLI, and GitHub Copilot status.
                        </div>
                      ) : (
                        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                          {(["openai", "antigravity", "claude", "copilot"] as const).map((cid) => {
                            const info = daemon.cliStatus?.providers.find((p) => p.id === cid);
                            const [title, subtitle] = CLI_TITLES[cid];
                            return (
                              <div
                                key={cid}
                                className={cn(
                                  "flex flex-col justify-between gap-3 border p-3.5",
                                  info?.active_for_session
                                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                                    : "border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
                                )}
                              >
                                <div className="space-y-1">
                                  <div className="flex items-center justify-between gap-2">
                                    <div className="flex items-center gap-2">
                                      <Terminal className="h-3.5 w-3.5 text-[var(--accent)]" />
                                      <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                                        {title}
                                      </span>
                                    </div>
                                    <span className="font-mono text-[10px] uppercase text-[var(--text-secondary)]">
                                      {info?.installed ? "Installed" : "Unavailable"}
                                    </span>
                                  </div>
                                  <div className="font-mono text-[10.5px] text-[var(--text-secondary)]">
                                    {subtitle} ·{" "}
                                    <span
                                      className={
                                        info?.authenticated
                                          ? "font-semibold text-[var(--success)]"
                                          : "text-[var(--warning)]"
                                      }
                                    >
                                      {info?.authenticated ? "Authenticated" : "Not signed in"}
                                    </span>
                                  </div>
                                  <div className="truncate font-mono text-[10px] text-[var(--text-secondary)]" title={info?.auth_detail}>
                                    {info?.auth_detail || "Checking status…"}
                                  </div>
                                  {info?.active_for_session && (
                                    <div className="font-mono text-[10px] text-[var(--accent)]">
                                      Active · {info.active_model || "connected"}
                                      {info.is_processing ? " · streaming" : ""}
                                    </div>
                                  )}
                                  {info?.last_error && (
                                    <div className="font-mono text-[10px] text-[var(--error)]">
                                      {info.last_error}
                                    </div>
                                  )}
                                </div>

                                <div className="flex flex-wrap items-center gap-1.5">
                                  <button
                                    type="button"
                                    disabled={cliBusy === cid || !info?.installed}
                                    onClick={() => void handleConnectCli(cid)}
                                    className={
                                      info?.active_for_session
                                        ? "btn-secondary btn-sm"
                                        : "btn-primary btn-sm"
                                    }
                                  >
                                    {cliBusy === cid
                                      ? "Connecting…"
                                      : info?.active_for_session
                                        ? "Reconnect"
                                        : "Use in Session"}
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => void handleCliLogin(cid)}
                                    className="btn-secondary btn-sm"
                                  >
                                    <ExternalLink className="h-3 w-3" /> Login
                                  </button>
                                  {info?.is_processing && (
                                    <button
                                      type="button"
                                      onClick={() => void daemon.cancelGeneration()}
                                      className="btn-secondary btn-sm"
                                    >
                                      Stop
                                    </button>
                                  )}
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </div>

                    {/* Provider API Keys */}
                    <div>
                      <div className="type-eyebrow mb-2">Provider API Keys</div>
                      {!isTauriRuntime() ? (
                        <div className="border border-dashed border-[var(--border-subtle)] p-3 text-[12px] text-[var(--text-secondary)]">
                          Launch the desktop app to configure API keys and probe providers.
                        </div>
                      ) : (
                        <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)]">
                          {(settings?.providers ?? []).map((p) => (
                            <div
                              key={p.id}
                              className="flex flex-wrap items-center justify-between gap-2 bg-[var(--bg-canvas)] p-2.5"
                            >
                              <div className="min-w-[140px]">
                                <div className="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                                  <KeyRound className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                                  {p.name || p.id}
                                </div>
                                <div className="font-mono text-[10px] text-[var(--text-secondary)]">
                                  {p.configured ? "Configured" : "Not configured"}
                                  {p.selected_model ? ` · ${p.selected_model}` : ""}
                                </div>
                              </div>
                              <div className="flex flex-1 items-center justify-end gap-1.5">
                                <input
                                  type="password"
                                  value={keyDrafts[p.id] ?? ""}
                                  onChange={(e) =>
                                    setKeyDrafts((prev) => ({ ...prev, [p.id]: e.target.value }))
                                  }
                                  placeholder="Enter new API key…"
                                  className="swiss-input h-7 w-44 px-2.5 text-[11.5px]"
                                />
                                <button
                                  type="button"
                                  disabled={probingId === p.id}
                                  onClick={() => void handleProbeAndDiscover(p.id)}
                                  className="btn-secondary btn-sm"
                                >
                                  {probingId === p.id ? "Testing…" : "Discover"}
                                </button>
                                <button
                                  type="button"
                                  onClick={() => void handleSaveKey(p.id)}
                                  className="btn-primary btn-sm"
                                >
                                  Save
                                </button>
                                {p.configured && (
                                  <button
                                    type="button"
                                    title={`Remove ${p.id} key`}
                                    aria-label={`Remove ${p.id} key`}
                                    onClick={() => void handleRemoveKey(p.id)}
                                    className="btn-tertiary btn-icon text-[var(--error)]"
                                  >
                                    <Trash2 className="h-3.5 w-3.5" />
                                  </button>
                                )}
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    {isTauriRuntime() && (
                      <div className="space-y-2.5 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5">
                        <div className="type-eyebrow">Add Custom OpenAI-Compatible Endpoint</div>
                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                          <input
                            value={customName}
                            onChange={(e) => setCustomName(e.target.value)}
                            placeholder="Provider name (e.g. vLLM Local)"
                            className="swiss-input h-8 px-2.5 text-[12px]"
                          />
                          <input
                            value={customUrl}
                            onChange={(e) => setCustomUrl(e.target.value)}
                            placeholder="Base URL (e.g. http://localhost:8000/v1)"
                            className="swiss-input h-8 px-2.5 font-mono text-[11.5px]"
                          />
                          <input
                            value={customModel}
                            onChange={(e) => setCustomModel(e.target.value)}
                            placeholder="Default model ID"
                            className="swiss-input h-8 px-2.5 font-mono text-[11.5px]"
                          />
                          <div className="flex gap-2">
                            <input
                              value={customContext}
                              onChange={(e) => setCustomContext(e.target.value)}
                              placeholder="Context window"
                              className="swiss-input h-8 flex-1 px-2.5 font-mono text-[11.5px]"
                            />
                            <button
                              type="button"
                              disabled={!customName.trim() || !customUrl.trim() || !customModel.trim()}
                              onClick={() => void handleAddCustomProvider()}
                              className="btn-primary btn-sm"
                            >
                              Add
                            </button>
                          </div>
                        </div>
                      </div>
                    )}

                    {daemon.activeDaemonSessionId && (
                      <div className="flex flex-wrap items-center justify-between gap-2 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5">
                        <div>
                          <div className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                            Engine Service Tier
                          </div>
                          <div className="text-[11px] text-[var(--text-secondary)]">
                            Controls live `alpha serve` speed tier for the attached session.
                          </div>
                        </div>
                        <div className="flex gap-1">
                          {["default", "fast", "ultra"].map((tier) => (
                            <button
                              key={tier}
                              type="button"
                              onClick={() => void daemon.setServiceTier(tier)}
                              className={
                                (daemon.snapshot?.service_tier || "default") === tier
                                  ? "btn-primary btn-sm font-mono"
                                  : "btn-secondary btn-sm font-mono"
                              }
                            >
                              {tier}
                            </button>
                          ))}
                        </div>
                      </div>
                    )}

                    <SkillsAndLoginParityCard />
                    <ExternalAgentsSection />
                  </div>
                )}

                {settingsTab === "credits" && (
                  <div className="space-y-4">
                    <div className="type-eyebrow">Live Engine Usage & Quota Windows</div>
                    {daemon.accountUsage ? (
                      <pre className="overflow-auto border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 font-mono text-[11px] text-[var(--text-primary)]">
                        {JSON.stringify(daemon.accountUsage, null, 2)}
                      </pre>
                    ) : (
                      <div className="border border-dashed border-[var(--border-subtle)] p-4 text-[12.5px] text-[var(--text-secondary)]">
                        No live provider quota snapshot yet. Remaining credits are displayed only
                        when reported by your active provider.
                      </div>
                    )}
                    {daemon.snapshot?.last_tokens && (
                      <div className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
                        <div className="type-eyebrow mb-2">Last Turn Token Metrics</div>
                        <pre className="font-mono text-[11px]">
                          {JSON.stringify(daemon.snapshot.last_tokens, null, 2)}
                        </pre>
                      </div>
                    )}
                  </div>
                )}

                {settingsTab === "workspace" && (
                  <div className="space-y-5">
                    <div>
                      <div className="type-eyebrow mb-2">MCP Servers</div>
                      <div className="mb-2.5 flex gap-2">
                        <input
                          value={mcpName}
                          onChange={(e) => setMcpName(e.target.value)}
                          placeholder="Server name"
                          className="swiss-input h-8.5 w-36 px-2.5 text-[12px]"
                        />
                        <input
                          value={mcpTarget}
                          onChange={(e) => setMcpTarget(e.target.value)}
                          placeholder="Command or target"
                          className="swiss-input h-8.5 flex-1 px-2.5 text-[12px]"
                        />
                        <button
                          type="button"
                          onClick={() => void handleAddMcp()}
                          className="btn-primary"
                        >
                          Add
                        </button>
                      </div>
                      <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)]">
                        {(settings?.mcp_servers ?? []).map((s) => (
                          <div
                            key={s.name}
                            className="flex items-center justify-between bg-[var(--bg-canvas)] px-3 py-2 text-[12px]"
                          >
                            <div className="min-w-0">
                              <div className="font-medium text-[var(--text-primary)]">{s.name}</div>
                              <div className="truncate font-mono text-[10.5px] text-[var(--text-secondary)]">
                                {s.target_label}
                              </div>
                            </div>
                            <button
                              type="button"
                              title={`Remove ${s.name}`}
                              aria-label={`Remove ${s.name}`}
                              onClick={async () => {
                                await alphaIpc.removeMcpServer(s.name);
                                await refreshSettings();
                              }}
                              className="btn-tertiary btn-icon text-[var(--error)]"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                            </button>
                          </div>
                        ))}
                      </div>
                    </div>

                    <SharedConfigParityCard />
                  </div>
                )}

                {settingsTab === "shortcuts" && (
                  <div className="space-y-4">
                    <label className="flex items-center justify-between border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5 cursor-pointer">
                      <div className="flex items-center gap-3">
                        <Gamepad2 className="h-4 w-4 text-[var(--accent)]" />
                        <div>
                          <div className="text-[12.5px] font-medium text-[var(--text-primary)]">
                            Auto-show Mini-Game Arcade During Generation
                          </div>
                          <div className="text-[11.5px] text-[var(--text-secondary)]">
                            Displays Runner, Shooter, or Pixel Racing above the composer while Alpha runs.
                          </div>
                        </div>
                      </div>
                      <input
                        type="checkbox"
                        checked={arcadeEnabled}
                        onChange={(e) => setArcadeEnabled(e.target.checked)}
                        className="h-4 w-4 accent-[var(--accent)]"
                      />
                    </label>

                    <div className="flex items-center justify-between border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5">
                      <div>
                        <div className="text-[12.5px] font-medium text-[var(--text-primary)]">
                          Sidebar Docking Side
                        </div>
                        <div className="text-[11.5px] text-[var(--text-secondary)]">
                          Currently docked on the {swappedSides ? "right" : "left"}.
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={toggleSwappedSides}
                        className="btn-secondary btn-sm"
                      >
                        Swap Sides
                      </button>
                    </div>

                    <div className="flex items-center justify-between border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5">
                      <div>
                        <div className="text-[12.5px] font-medium text-[var(--text-primary)]">
                          Reset Panel Layout
                        </div>
                        <div className="text-[11.5px] text-[var(--text-secondary)]">
                          Restores default widths, collapsed inspector, and left docking.
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={resetLayout}
                        className="btn-secondary btn-sm"
                      >
                        Reset
                      </button>
                    </div>

                    <div>
                      <div className="type-eyebrow mb-2">Keyboard Shortcuts</div>
                      <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                        {SHORTCUTS.map((s) => (
                          <div
                            key={s.keys}
                            className="flex items-center justify-between px-3.5 py-2 text-[12.5px]"
                          >
                            <span className="text-[var(--text-secondary)]">{s.desc}</span>
                            <kbd className="border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                              {s.keys}
                            </kbd>
                          </div>
                        ))}
                      </div>
                    </div>
                  </div>
                )}
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
