import { useEffect, useState } from "react";
import {
  Bot,
  Cpu,
  Eye,
  KeyRound,
  Mic,
  Monitor,
  Palette,
  Plug,
  Plus,
  Shield,
  Sliders,
  Terminal,
  Trash2,
  UserCheck,
  Volume2,
  VolumeX,
} from "lucide-react";
import { KeyReveal, SwipeRow } from "../components/react-bits";
import { ExternalAgentsSection } from "../components/settings/ExternalAgentsSection";
import { Button, Input, PageHeader, Select, StatusBadge, ToggleSwitch } from "../components/ui";
import { useAppStore, type SettingsSection } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useTheme } from "../lib/theme";
import type {
  ModelDiscoveryResult,
  ProviderDiagnosticReport,
  ProviderGenerationTestResult,
  ProviderRegistryEntry,
  SaveSettingsInput,
  ThemeMode,
  VoiceDeviceInfo,
  VoiceSettings,
  VoiceStatus,
  VoiceTtsVoice,
} from "../lib/types";
import { cn } from "../lib/utils";

const SECTIONS: { id: SettingsSection; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: "general", label: "General", icon: Sliders },
  { id: "appearance", label: "Appearance", icon: Palette },
  { id: "providers", label: "Models & providers", icon: Cpu },
  { id: "voice", label: "Voice", icon: Mic },
  { id: "accounts", label: "Accounts", icon: UserCheck },
  { id: "mcp", label: "MCP integrations", icon: Plug },
  { id: "agents", label: "Agent limits", icon: Bot },
  { id: "permissions", label: "Permissions", icon: Eye },
  { id: "privacy", label: "Privacy", icon: Shield },
  { id: "resources", label: "Resources", icon: Sliders },
  { id: "advanced", label: "Advanced CLI", icon: Terminal },
];

export default function SettingsPage() {
  const {
    settings,
    settingsSection: section,
    setSettingsSection: setSection,
    overview,
    refreshSettings,
    refreshAll,
    pushToast,
  } = useAppStore();
  const { mode, setMode } = useTheme();
  const [saving, setSaving] = useState(false);

  // Write-only API key draft (cleared immediately after save; stored keys are never read back).
  const [keyProvider, setKeyProvider] = useState("openai");
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [keyRowId, setKeyRowId] = useState<string | null>(null);
  const [keyRowDraft, setKeyRowDraft] = useState("");
  const [removingKeyId, setRemovingKeyId] = useState<string | null>(null);
  const [keyFeedback, setKeyFeedback] = useState<{
    tone: "success" | "error";
    providerId: string;
    message: string;
  } | null>(null);
  const [registry, setRegistry] = useState<ProviderRegistryEntry[]>([]);
  const [probingId, setProbingId] = useState<string | null>(null);
  const [diagnosingId, setDiagnosingId] = useState<string | null>(null);
  const [testingGenId, setTestingGenId] = useState<string | null>(null);
  const [diagnostics, setDiagnostics] = useState<Record<string, ProviderDiagnosticReport>>({});
  const [genTests, setGenTests] = useState<Record<string, ProviderGenerationTestResult>>({});
  const [manualModelDrafts, setManualModelDrafts] = useState<Record<string, string>>({});
  const [discoveringId, setDiscoveringId] = useState<string | null>(null);
  const [discovered, setDiscovered] = useState<Record<string, ModelDiscoveryResult>>({});
  const [modelFilter, setModelFilter] = useState<Record<string, string>>({});
  const [customId, setCustomId] = useState("");
  const [customName, setCustomName] = useState("");
  const [customUrl, setCustomUrl] = useState("");
  const [customModel, setCustomModel] = useState("");

  const [voiceSettings, setVoiceSettings] = useState<VoiceSettings | null>(null);
  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [voiceDevices, setVoiceDevices] = useState<VoiceDeviceInfo[]>([]);
  const [ttsVoices, setTtsVoices] = useState<VoiceTtsVoice[]>([]);
  const [voiceAdvanced, setVoiceAdvanced] = useState(false);
  const [jarvisModality, setJarvisModality] = useState<"auto" | "voice_subtitles" | "text_only">("auto");

  useEffect(() => {
    if (section !== "voice" || !isTauriRuntime()) return;
    let cancelled = false;
    void Promise.all([
      alphaIpc.voiceGetStatus(),
      alphaIpc.voiceListDevices(),
      alphaIpc.voiceListVoices(),
      alphaIpc.jarvisGetState(),
    ])
      .then(([st, devs, voices, js]) => {
        if (cancelled) return;
        if (st) {
          setVoiceStatus(st);
          setVoiceSettings(st.settings);
        }
        setVoiceDevices(devs);
        setTtsVoices(voices);
        if (js) setJarvisModality(js.response_modality);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [section]);

  const patchVoice = async (patch: Partial<VoiceSettings>) => {
    if (!voiceSettings) return;
    const next = { ...voiceSettings, ...patch };
    setVoiceSettings(next);
    if (!isTauriRuntime()) return;
    try {
      const saved = await alphaIpc.voiceSaveSettings(next);
      setVoiceSettings(saved);
      const st = await alphaIpc.voiceGetStatus();
      if (st) setVoiceStatus(st);
    } catch (e) {
      pushToast({ title: "Could not save voice settings", description: String(e), tone: "error" });
    }
  };

  useEffect(() => {
    if (section !== "providers" || !isTauriRuntime()) return;
    let cancelled = false;
    void alphaIpc
      .listProvidersRegistry()
      .then((list) => {
        if (cancelled) return;
        setRegistry(list);
        const nonLocal = list.filter((p) => !p.local);
        if (nonLocal.length > 0) {
          setKeyProvider((curr) => (nonLocal.some((p) => p.id === curr) ? curr : nonLocal[0].id));
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [section, settings?.providers]);

  const handleProbeProvider = async (id: string) => {
    setProbingId(id);
    try {
      const res = await alphaIpc.probeProviderEndpoint(id);
      pushToast({
        title: res.reachable ? `Probe: ${id}` : `Unreachable: ${id}`,
        description: res.message,
        tone: res.reachable && (res.status_code ?? 500) < 400 ? "success" : "warning",
      });
    } catch (e) {
      pushToast({ title: "Probe failed", description: String(e), tone: "error" });
    } finally {
      setProbingId(null);
    }
  };

  const handleDiscoverModels = async (id: string) => {
    setDiscoveringId(id);
    try {
      const res = await alphaIpc.discoverProviderModels(id);
      setDiscovered((prev) => ({ ...prev, [id]: res }));
      pushToast({
        title: res.models.length > 0 ? `Found ${res.models.length} models` : `No models returned (${id})`,
        description: res.message,
        tone: res.models.length > 0 ? "success" : "warning",
      });
    } catch (e) {
      pushToast({ title: "Model discovery failed", description: String(e), tone: "error" });
    } finally {
      setDiscoveringId(null);
    }
  };

  const handleDiagnoseProvider = async (id: string) => {
    setDiagnosingId(id);
    try {
      const report = await alphaIpc.diagnoseProvider(id);
      setDiagnostics((prev) => ({ ...prev, [id]: report }));
      pushToast({
        title: report.config_valid && report.auth_configured ? `Diagnostics: ${id}` : `Issue detected: ${id}`,
        description: report.message,
        tone: report.http_status && report.http_status >= 400 ? "warning" : report.auth_configured ? "info" : "warning",
      });
    } catch (e) {
      pushToast({ title: "Diagnostics failed", description: String(e), tone: "error" });
    } finally {
      setDiagnosingId(null);
    }
  };

  const handleTestGeneration = async (id: string) => {
    setTestingGenId(id);
    try {
      const res = await alphaIpc.testProviderGeneration(id);
      setGenTests((prev) => ({ ...prev, [id]: res }));
      pushToast({
        title: res.ok ? `Generation OK (${res.duration_ms}ms)` : `Generation failed: ${id}`,
        description: res.ok ? `${res.model_id} responded.` : res.error ?? "Unknown error",
        tone: res.ok ? "success" : "error",
      });
    } catch (e) {
      pushToast({ title: "Generation test failed", description: String(e), tone: "error" });
    } finally {
      setTestingGenId(null);
    }
  };

  const handleAddManualModel = async (providerId: string) => {
    const mid = (manualModelDrafts[providerId] ?? "").trim();
    if (!mid) return;
    try {
      const updated = await alphaIpc.addManualProviderModel(providerId, mid);
      setRegistry(updated);
      setManualModelDrafts((prev) => ({ ...prev, [providerId]: "" }));
      await refreshSettings();
      pushToast({ title: "Manual model saved", description: `${providerId} · ${mid}`, tone: "success" });
    } catch (e) {
      pushToast({ title: "Could not save manual model", description: String(e), tone: "error" });
    }
  };

  const handleUseDiscoveredModel = async (providerId: string, modelId: string) => {
    try {
      await alphaIpc.setProviderModel(providerId, modelId);
      const updated = await alphaIpc.listProvidersRegistry();
      setRegistry(updated);
      await refreshSettings();
      pushToast({ title: `Model updated`, description: `${providerId} · ${modelId}`, tone: "success" });
    } catch (e) {
      pushToast({ title: "Could not set model", description: String(e), tone: "error" });
    }
  };

  const handleAddCustomProvider = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!customId.trim() || !customName.trim() || !customUrl.trim()) return;
    setSaving(true);
    try {
      const list = await alphaIpc.saveCustomProvider({
        id: customId.trim(),
        name: customName.trim(),
        base_url: customUrl.trim(),
        protocol: "openai_compatible",
        env_var: "",
        default_model: customModel.trim() || "local-model",
        streaming: true,
        tool_calling: false,
        vision: false,
        structured_output: false,
        context_window: 32768,
        output_limit: 4096,
        local: customUrl.includes("127.0.0.1") || customUrl.includes("localhost"),
      });
      setRegistry(list);
      setCustomId("");
      setCustomName("");
      setCustomUrl("");
      setCustomModel("");
      await refreshSettings();
      pushToast({ title: "Custom provider added", tone: "success" });
    } catch (err) {
      pushToast({ title: "Could not add custom provider", description: String(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  // Add MCP server inputs
  const [mcpName, setMcpName] = useState("");
  const [mcpTransport, setMcpTransport] = useState("stdio");
  const [mcpTarget, setMcpTarget] = useState("");
  const [removingMcpName, setRemovingMcpName] = useState<string | null>(null);

  const handleRemoveMcp = async (name: string) => {
    if (removingMcpName) return;
    setRemovingMcpName(name);
    try {
      await alphaIpc.removeMcpServer(name);
      await refreshSettings();
      pushToast({ title: `Removed ${name}`, tone: "info" });
    } catch (err) {
      pushToast({ title: "Could not remove MCP server", description: String(err), tone: "error" });
      throw err;
    } finally {
      setRemovingMcpName(null);
    }
  };

  const updateSetting = async (patch: SaveSettingsInput) => {
    setSaving(true);
    try {
      await alphaIpc.saveSettings(patch);
      await refreshSettings();
      pushToast({ title: "Settings saved", tone: "success" });
    } catch (e) {
      pushToast({ title: "Could not save settings", description: String(e), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const saveKeyForProvider = async (providerId: string, rawKey: string, inline: boolean) => {
    const clean = rawKey.trim();
    if (!clean) return;
    setSaving(true);
    setKeyFeedback(null);
    try {
      const res = await alphaIpc.saveProviderKey(providerId, clean);
      if (inline) {
        setKeyRowDraft("");
        if (res.ok) setKeyRowId(null);
      } else {
        setApiKeyDraft("");
      }
      setKeyFeedback({
        tone: res.ok ? "success" : "error",
        providerId,
        message: res.message,
      });
      pushToast({
        title: res.ok ? "Credential stored" : "Could not store key",
        description: res.message,
        tone: res.ok ? "success" : "error",
      });
      if (isTauriRuntime()) {
        const updated = await alphaIpc.listProvidersRegistry();
        setRegistry(updated);
      }
      void refreshAll();
    } catch (err) {
      const message = String(err);
      setKeyFeedback({ tone: "error", providerId, message });
      pushToast({ title: "Could not store key", description: message, tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleSaveKey = async (e: React.FormEvent) => {
    e.preventDefault();
    await saveKeyForProvider(keyProvider, apiKeyDraft, false);
  };

  const handleRemoveKey = async (providerId: string) => {
    if (removingKeyId) return;
    setRemovingKeyId(providerId);
    setKeyFeedback(null);
    try {
      const res = await alphaIpc.removeProviderKey(providerId);
      setKeyFeedback({
        tone: res.ok ? "success" : "error",
        providerId,
        message: res.message,
      });
      pushToast({
        title: res.ok ? "Credential removed" : "Could not remove key",
        description: res.message,
        tone: res.ok ? "info" : "error",
      });
      if (isTauriRuntime()) {
        const updated = await alphaIpc.listProvidersRegistry();
        setRegistry(updated);
      }
      void refreshAll();
    } catch (err) {
      const message = String(err);
      setKeyFeedback({ tone: "error", providerId, message });
      pushToast({ title: "Could not remove key", description: message, tone: "error" });
    } finally {
      setRemovingKeyId(null);
    }
  };

  const handleAddMcp = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!mcpName.trim() || !mcpTarget.trim()) return;
    setSaving(true);
    try {
      await alphaIpc.addMcpServer(mcpName.trim(), mcpTransport, mcpTarget.trim());
      setMcpName("");
      setMcpTarget("");
      await refreshSettings();
      pushToast({ title: "MCP server added", tone: "success" });
    } catch (err) {
      pushToast({ title: "Could not add MCP server", description: String(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mx-auto max-w-[1040px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="Preferences"
        title="Settings"
        description="Appearance, providers, integrations, desktop permissions, and runtime limits."
      />

      <div className="grid grid-cols-1 gap-10 md:grid-cols-[196px_minmax(0,1fr)]">
        {/* Compact Borderless Settings Index */}
        <nav aria-label="Settings sections" className="space-y-0.5 md:border-r md:border-[var(--border-subtle)] md:pr-5">
          {SECTIONS.map((s) => {
            const Icon = s.icon;
            const active = section === s.id;
            return (
              <button
                key={s.id}
                type="button"
                onClick={() => setSection(s.id)}
                className={cn(
                  "relative flex h-8 w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 text-left text-[12.5px] transition-colors cursor-pointer",
                  active
                    ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]"
                )}
              >
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full bg-[var(--accent)]"
                  />
                )}
                <Icon
                  className={cn("h-3.5 w-3.5 shrink-0", active ? "text-[var(--accent)]" : "text-[var(--text-tertiary)]")}
                  aria-hidden="true"
                />
                <span className="truncate">{s.label}</span>
              </button>
            );
          })}
        </nav>

        {/* Open Architectural Content Column (no boxed wrapper) */}
        <div className="max-w-[660px] space-y-6">
          {section === "general" && (
            <>
              <div>
                <h2 className="type-section">General</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">Everyday workspace defaults.</p>
              </div>
              <div className="border-y border-[var(--border-subtle)] py-2">
                <ToggleSwitch
                  checked={settings?.auto_open_last_project ?? true}
                  onChange={(v) => void updateSetting({ auto_open_last_project: v })}
                  label="Remember last active workspace"
                  description="Highlight your most recently used project in the sidebar."
                  disabled={saving}
                />
              </div>
              <dl className="space-y-2 text-[12.5px]">
                <div className="flex flex-wrap justify-between gap-2">
                  <dt className="text-[var(--text-secondary)]">Desktop settings</dt>
                  <dd className="font-mono text-[11.5px] text-[var(--text-primary)]">
                    {settings?.config_path ?? "~/.alpha/desktop-settings.json"}
                  </dd>
                </div>
                <div className="flex flex-wrap justify-between gap-2">
                  <dt className="text-[var(--text-secondary)]">MCP config</dt>
                  <dd className="font-mono text-[11.5px] text-[var(--text-primary)]">
                    {settings?.mcp_config_path ?? "~/.alpha/mcp.json"}
                  </dd>
                </div>
              </dl>
            </>
          )}

          {section === "appearance" && (
            <>
              <div>
                <h2 className="type-section">Appearance</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Strict monochrome dark and light themes crafted with Geist Sans and Geist Mono.
                </p>
              </div>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                {(["dark", "light", "system"] as ThemeMode[]).map((opt) => {
                  const selected = mode === opt;
                  return (
                    <button
                      key={opt}
                      type="button"
                      onClick={() => {
                        setMode(opt);
                        void updateSetting({ theme: opt });
                      }}
                      className={cn(
                        "rounded-[var(--radius-md)] border p-4 text-left transition-colors cursor-pointer",
                        selected
                          ? "border-[var(--accent)] bg-[var(--bg-surface)]"
                          : "border-[var(--border-subtle)] bg-transparent hover:border-[var(--border)]"
                      )}
                    >
                      <Monitor className="mb-2 h-3.5 w-3.5 text-[var(--text-secondary)]" aria-hidden="true" />
                      <p className="text-[13.5px] font-medium capitalize text-[var(--text-primary)]">{opt}</p>
                      <p className="mt-0.5 font-mono text-[11px] text-[var(--text-tertiary)]">
                        {opt === "dark" ? "#08090B" : opt === "light" ? "#FFFFFF" : "match OS"}
                      </p>
                    </button>
                  );
                })}
              </div>
              <div className="border-t border-[var(--border-subtle)] pt-3">
                <ToggleSwitch
                  checked={settings?.reduce_motion_override ?? false}
                  onChange={(v) => void updateSetting({ reduce_motion_override: v })}
                  label="Prefer minimal motion"
                  description="Works alongside your operating system reduced-motion setting."
                  disabled={saving}
                />
              </div>
            </>
          )}

          {section === "providers" && (
            <>
              <div>
                <h2 className="type-section">Models & providers</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  API keys are stored in your OS credential vault (Windows Credential Manager) and never read back after saving.
                </p>
              </div>

              {registry.length === 0 && (settings?.providers ?? []).length === 0 ? (
                <p className="border-y border-[var(--border-subtle)] py-4 text-[13px] text-[var(--text-tertiary)]">
                  Connect inside the Tauri desktop shell to detect configured providers.
                </p>
              ) : (
                <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                  {(registry.length > 0 ? registry : []).map((p) => {
                    const disc = discovered[p.id];
                    const diag = diagnostics[p.id];
                    const genTest = genTests[p.id];
                    const activeModelForProvider = p.selected_model || p.default_model;
                    return (
                    <li key={p.id} className="py-3 space-y-2.5">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="min-w-0">
                          <p className="text-[13.5px] font-medium text-[var(--text-primary)]">{p.name}</p>
                          <p className="text-[12px] text-[var(--text-secondary)]">{p.description}</p>
                          <p className="mt-1 font-mono text-[10.5px] text-[var(--text-tertiary)] break-all">
                            {p.protocol} · {p.base_url} · model: {activeModelForProvider || "(unset)"}
                            {p.capabilities.streaming ? " · stream" : ""}
                            {p.capabilities.tool_calling ? " · tools" : ""}
                            {p.capabilities.vision ? " · vision" : ""}
                            {p.local ? " · local" : ""}
                          </p>
                          {p.shadowed_builtin && (
                            <p className="mt-1 text-[11.5px] text-[var(--warning)]">
                              Legacy custom config overrides built-in <span className="font-mono">{p.id}</span>. Verify its base URL, API key, and model ID.
                            </p>
                          )}
                        </div>
                        <div className="flex flex-wrap items-center gap-1.5">
                          {!p.local && (
                            <Button
                              size="sm"
                              variant={keyRowId === p.id ? "primary" : "secondary"}
                              onClick={() => {
                                setKeyFeedback(null);
                                if (keyRowId === p.id) {
                                  setKeyRowId(null);
                                  setKeyRowDraft("");
                                } else {
                                  setKeyRowId(p.id);
                                  setKeyRowDraft("");
                                  setKeyProvider(p.id);
                                }
                              }}
                            >
                              <KeyRound className="h-3 w-3" aria-hidden="true" />
                              {p.configured ? "Update key" : "Set key"}
                            </Button>
                          )}
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={discoveringId === p.id}
                            onClick={() => void handleDiscoverModels(p.id)}
                          >
                            {discoveringId === p.id ? "Discovering…" : "Discover models"}
                          </Button>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={diagnosingId === p.id}
                            onClick={() => void handleDiagnoseProvider(p.id)}
                          >
                            {diagnosingId === p.id ? "Diagnosing…" : "Diagnose"}
                          </Button>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={testingGenId === p.id || (!p.configured && !p.local)}
                            onClick={() => void handleTestGeneration(p.id)}
                          >
                            {testingGenId === p.id ? "Testing…" : "Test generation"}
                          </Button>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={probingId === p.id}
                            onClick={() => void handleProbeProvider(p.id)}
                          >
                            {probingId === p.id ? "Probing…" : "Probe"}
                          </Button>
                          <StatusBadge tone={p.configured ? "success" : "neutral"}>
                            {p.configured ? "Configured" : p.local ? "Local" : "Not configured"}
                          </StatusBadge>
                        </div>
                      </div>

                      {!p.local && keyRowId === p.id && (
                        <form
                          onSubmit={(e) => {
                            e.preventDefault();
                            void saveKeyForProvider(p.id, keyRowDraft, true);
                          }}
                          className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] p-3 space-y-2"
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2 text-[11.5px]">
                            <span className="text-[var(--text-secondary)]">
                              Stored write-only as{" "}
                              <code className="font-mono text-[var(--text-primary)]">{p.env_var || "(unset)"}</code>{" "}
                              in your OS credential vault.
                            </span>
                            {p.configured && (
                              <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                disabled={removingKeyId === p.id}
                                onClick={() => void handleRemoveKey(p.id)}
                              >
                                <Trash2 className="h-3 w-3" aria-hidden="true" />
                                {removingKeyId === p.id ? "Removing…" : "Remove key"}
                              </Button>
                            )}
                          </div>
                          <div className="flex flex-wrap gap-2">
                            <Input
                              type="password"
                              autoComplete="off"
                              value={keyRowDraft}
                              onChange={(e) => setKeyRowDraft(e.target.value)}
                              placeholder={`Paste API key for ${p.name} — never echoed back`}
                              aria-label={`API key for ${p.name}`}
                              className="h-8 flex-1 min-w-[200px]"
                            />
                            <Button type="submit" size="sm" variant="primary" disabled={saving || !keyRowDraft.trim()}>
                              {saving ? "Saving…" : "Save key"}
                            </Button>
                            <Button
                              type="button"
                              size="sm"
                              variant="ghost"
                              onClick={() => {
                                setKeyRowId(null);
                                setKeyRowDraft("");
                              }}
                            >
                              Cancel
                            </Button>
                          </div>
                          {keyRowDraft.trim().length > 0 && (
                            <KeyReveal
                              value={keyRowDraft}
                              label="Unsaved API key draft"
                              mode="hold"
                              copyable={false}
                              hideAfter={4000}
                              radius={8}
                            />
                          )}
                        </form>
                      )}

                      {keyFeedback && keyFeedback.providerId === p.id && (
                        <p
                          role={keyFeedback.tone === "error" ? "alert" : "status"}
                          className={cn(
                            "text-[11.5px]",
                            keyFeedback.tone === "error" ? "text-[var(--danger)]" : "text-[var(--text-secondary)]"
                          )}
                        >
                          {keyFeedback.message}
                        </p>
                      )}

                      <div className="flex flex-wrap items-center gap-2">
                        <Input
                          value={manualModelDrafts[p.id] ?? ""}
                          onChange={(e) =>
                            setManualModelDrafts((prev) => ({ ...prev, [p.id]: e.target.value }))
                          }
                          placeholder={`Add exact manual model ID for ${p.id}…`}
                          aria-label={`Manual model ID for ${p.name}`}
                          className="h-7 flex-1 min-w-[200px] font-mono text-[11.5px]"
                        />
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={!(manualModelDrafts[p.id] ?? "").trim()}
                          onClick={() => void handleAddManualModel(p.id)}
                        >
                          Use manual ID
                        </Button>
                      </div>

                      {diag && (
                        <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-[11.5px] space-y-1">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <span className="font-medium text-[var(--text-primary)]">
                              Diagnostic · {diag.discovery_status}
                              {diag.http_status ? ` (HTTP ${diag.http_status})` : ""}
                              {diag.error_category ? ` · ${diag.error_category}` : ""}
                            </span>
                            {diag.request_id && (
                              <span className="font-mono text-[10px] text-[var(--text-tertiary)]">
                                req: {diag.request_id}
                              </span>
                            )}
                          </div>
                          <p className="font-mono text-[10.5px] text-[var(--text-tertiary)] break-all">
                            {diag.endpoint_url} · catalog: {diag.discovered_count} · selected in catalog:{" "}
                            {diag.selected_model_in_catalog === null
                              ? "unknown"
                              : diag.selected_model_in_catalog
                                ? "yes"
                                : "no"}
                          </p>
                          <p className="text-[var(--text-secondary)]">{diag.message}</p>
                          {diag.suggested_action && (
                            <p className="text-[var(--text-primary)]">Next step: {diag.suggested_action}</p>
                          )}
                        </div>
                      )}

                      {genTest && (
                        <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-[11.5px] space-y-1">
                          <p className="font-medium text-[var(--text-primary)]">
                            Generation test: {genTest.ok ? "Passed" : "Failed"} · {genTest.model_id} · {genTest.duration_ms}ms
                          </p>
                          <p className="font-mono text-[10.5px] text-[var(--text-tertiary)] break-all">
                            {genTest.endpoint_url}
                          </p>
                          {genTest.ok && genTest.output_preview && (
                            <p className="text-[var(--text-secondary)]">Reply: {genTest.output_preview}</p>
                          )}
                          {!genTest.ok && genTest.error && (
                            <p className="text-[var(--danger)]">{genTest.error}</p>
                          )}
                        </div>
                      )}

                      {disc && (
                        <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 space-y-2">
                          <div className="flex items-center justify-between gap-2 text-[11px] text-[var(--text-secondary)]">
                            <span>{disc.message}</span>
                            <span className="font-mono text-[10px] text-[var(--text-tertiary)] truncate">{disc.endpoint}</span>
                          </div>
                          {disc.models.length > 0 && (
                            <>
                              {disc.models.length > 10 && (
                                <Input
                                  value={modelFilter[p.id] ?? ""}
                                  onChange={(e) =>
                                    setModelFilter((prev) => ({ ...prev, [p.id]: e.target.value }))
                                  }
                                  placeholder={`Filter ${disc.models.length} discovered models…`}
                                  aria-label={`Filter discovered models for ${p.name}`}
                                  className="h-7 text-[11.5px]"
                                />
                              )}
                              <ul className="max-h-48 divide-y divide-[var(--border-subtle)] overflow-y-auto">
                                {disc.models
                                  .filter((m) => {
                                    const q = (modelFilter[p.id] ?? "").trim().toLowerCase();
                                    return !q || m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q);
                                  })
                                  .map((m) => (
                                    <li key={m.id} className="flex flex-wrap items-center justify-between gap-2 py-1.5 text-[11.5px]">
                                      <div className="min-w-0">
                                        <span className="font-mono text-[var(--text-primary)] break-all">{m.id}</span>
                                        <span className="ml-2 font-mono text-[10px] text-[var(--text-tertiary)]">
                                          {m.context_length ? `${Math.round(m.context_length / 1000)}k ctx` : ""}
                                          {m.supports_vision ? " · vision" : ""}
                                          {m.supports_tools ? " · tools" : ""}
                                          {m.supports_streaming ? " · stream" : ""}
                                          {m.supports_chat === false ? " · non-chat" : ""}
                                          {m.pricing_input_per_m != null ? ` · $${m.pricing_input_per_m}/M in` : ""}
                                          {m.inference_providers.length > 0 ? ` · ${m.inference_providers.slice(0, 3).join(",")}` : ""}
                                        </span>
                                      </div>
                                      <Button size="sm" variant="ghost" onClick={() => void handleUseDiscoveredModel(p.id, m.id)}>
                                        Use model
                                      </Button>
                                    </li>
                                  ))}
                              </ul>
                            </>
                          )}
                        </div>
                      )}
                    </li>
                    );
                  })}
                </ul>
              )}

              <form onSubmit={handleSaveKey} className="space-y-3 pt-2">
                <div className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
                  <KeyRound className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />
                  <span>Add or replace API key (write-only)</span>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Select
                    aria-label="Provider for API key"
                    value={keyProvider}
                    onChange={(e) => {
                      setKeyProvider(e.target.value);
                      setKeyFeedback(null);
                    }}
                  >
                    {(() => {
                      const seen = new Set<string>();
                      const opts = registry.filter((r) => {
                        if (r.local || seen.has(r.id)) return false;
                        seen.add(r.id);
                        return true;
                      });
                      if (opts.length > 0) {
                        return opts.map((r) => (
                          <option key={r.id} value={r.id}>
                            {r.name} ({r.id}) · {r.configured ? "configured" : "no key"}
                          </option>
                        ));
                      }
                      return [
                        ["anthropic", "Anthropic"],
                        ["openai", "OpenAI"],
                        ["gemini", "Google Gemini"],
                        ["deepseek", "DeepSeek"],
                        ["mistral", "Mistral AI"],
                        ["openrouter", "OpenRouter"],
                        ["groq", "Groq"],
                        ["together", "Together AI"],
                        ["fireworks", "Fireworks AI"],
                        ["huggingface", "Hugging Face Inference"],
                        ["zai", "Z.AI GLM"],
                        ["nararouter", "NaraRouter"],
                      ].map(([id, label]) => (
                        <option key={id} value={id}>
                          {label}
                        </option>
                      ));
                    })()}
                  </Select>
                  <Input
                    type="password"
                    autoComplete="off"
                    value={apiKeyDraft}
                    onChange={(e) => setApiKeyDraft(e.target.value)}
                    placeholder="Paste API key — never echoed back"
                    className="flex-1 min-w-[210px]"
                    aria-label="API key"
                  />
                  <Button type="submit" variant="primary" disabled={saving || !apiKeyDraft.trim()}>
                    {saving ? "Saving…" : "Save key"}
                  </Button>
                </div>
                {keyFeedback && keyFeedback.providerId === keyProvider && (
                  <p
                    role={keyFeedback.tone === "error" ? "alert" : "status"}
                    className={cn(
                      "text-[11.5px]",
                      keyFeedback.tone === "error" ? "text-[var(--danger)]" : "text-[var(--text-secondary)]"
                    )}
                  >
                    {keyFeedback.message}
                  </p>
                )}
                {apiKeyDraft.trim().length > 0 && (
                  <div className="space-y-1.5 pt-1">
                    <KeyReveal
                      value={apiKeyDraft}
                      label="Unsaved API key draft"
                      mode="hold"
                      copyable={false}
                      hideAfter={4000}
                      radius={8}
                    />
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">
                      Local preview of your unsaved draft only. Masking is not encryption — saved keys stay write-only and are never read back.
                    </p>
                  </div>
                )}
              </form>

              <form onSubmit={handleAddCustomProvider} className="space-y-2.5 border-t border-[var(--border-subtle)] pt-5">
                <p className="text-[13px] font-medium text-[var(--text-primary)]">Add custom OpenAI-compatible provider</p>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <Input value={customId} onChange={(e) => setCustomId(e.target.value)} placeholder="id (e.g. vllm-local)" />
                  <Input value={customName} onChange={(e) => setCustomName(e.target.value)} placeholder="Display name" />
                  <Input value={customUrl} onChange={(e) => setCustomUrl(e.target.value)} placeholder="http://127.0.0.1:8000/v1" />
                  <Input value={customModel} onChange={(e) => setCustomModel(e.target.value)} placeholder="Default model id" />
                </div>
                <Button type="submit" size="sm" variant="secondary" disabled={saving || !customId.trim() || !customName.trim() || !customUrl.trim()}>
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  Register custom provider
                </Button>
              </form>
            </>
          )}

          {section === "voice" && (
            <div className="space-y-6">
              <div>
                <h2 className="type-section">Voice</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Local-first speech input and interruptible voice output for ALPHA CODE and ALPHA VISION. Audio is never retained on disk by default.
                </p>
              </div>

              {!isTauriRuntime() || !voiceSettings ? (
                <p className="border-y border-[var(--border-subtle)] py-4 text-[13px] text-[var(--text-tertiary)]">
                  Launch ALPHA CODE Desktop via Tauri to configure microphones, local Whisper/Piper, and Windows SAPI voices.
                </p>
              ) : (
                <>
                  <div className="flex flex-wrap gap-3 border-y border-[var(--border-subtle)] py-3 font-mono text-[11px] text-[var(--text-secondary)]">
                    <span>Mic: {voiceStatus?.native_mic_available ? "detected" : "not found"}</span>
                    <span>· Whisper CLI: {voiceStatus?.local_whisper_available ? "installed" : "not installed"}</span>
                    <span>· Piper CLI: {voiceStatus?.local_piper_available ? "installed" : "not installed"}</span>
                    <span>· Windows SAPI: {voiceStatus?.windows_sapi_available ? "available" : "n/a"}</span>
                  </div>

                  <ToggleSwitch
                    checked={voiceSettings.enabled}
                    onChange={(v) => void patchVoice({ enabled: v })}
                    label="Enable voice features"
                    description="Allow explicit microphone capture, dictation, and spoken responses."
                  />

                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">ALPHA response modality</span>
                      <Select
                        value={jarvisModality}
                        onChange={(e) => {
                          const next = e.target.value as "auto" | "voice_subtitles" | "text_only";
                          setJarvisModality(next);
                          void alphaIpc.jarvisSetModality(next).catch(() => {});
                        }}
                        className="w-full"
                      >
                        <option value="auto">Automatic (speak for voice, text for typed)</option>
                        <option value="voice_subtitles">Voice + synchronized subtitles</option>
                        <option value="text_only">Text only (no auto-speech)</option>
                      </Select>
                    </label>

                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">Default microphone</span>
                      <Select
                        value={voiceSettings.microphone_name ?? ""}
                        onChange={(e) => void patchVoice({ microphone_name: e.target.value || null })}
                        className="w-full"
                      >
                        <option value="">System default</option>
                        {voiceDevices.map((d) => (
                          <option key={d.name} value={d.name}>
                            {d.name}{d.is_default ? " (default)" : ""}
                          </option>
                        ))}
                      </Select>
                    </label>

                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">Input language</span>
                      <Select
                        value={voiceSettings.input_language}
                        onChange={(e) => void patchVoice({ input_language: e.target.value })}
                        className="w-full"
                      >
                        <option value="auto">Auto-detect</option>
                        <option value="en">English</option>
                        <option value="en-IN">English (India)</option>
                        <option value="ta">Tamil (requires multilingual Whisper)</option>
                        <option value="hi">Hindi (requires multilingual Whisper)</option>
                      </Select>
                    </label>

                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">Speech recognition engine</span>
                      <Select
                        value={voiceSettings.stt_engine}
                        onChange={(e) => void patchVoice({ stt_engine: e.target.value })}
                        className="w-full"
                      >
                        <option value="local_whisper">Local Whisper CLI (privacy-first)</option>
                        <option value="local_http">Local / HTTP OpenAI-compatible STT</option>
                        <option value="web_speech">Browser Web Speech dictation</option>
                      </Select>
                    </label>

                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">Whisper model size</span>
                      <Select
                        value={voiceSettings.whisper_model}
                        onChange={(e) => void patchVoice({ whisper_model: e.target.value })}
                        className="w-full"
                      >
                        <option value="tiny">tiny (fastest CPU)</option>
                        <option value="base">base (recommended for 4 GB VRAM / CPU)</option>
                        <option value="small">small (higher accuracy)</option>
                        <option value="medium">medium (heavy RAM/VRAM)</option>
                      </Select>
                    </label>

                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">Text-to-speech engine</span>
                      <Select
                        value={voiceSettings.tts_engine}
                        onChange={(e) => void patchVoice({ tts_engine: e.target.value })}
                        className="w-full"
                      >
                        <option value="windows_sapi">Windows SAPI (built-in offline)</option>
                        <option value="local_piper">Piper CLI (if installed)</option>
                        <option value="web_speech">WebView SpeechSynthesis</option>
                      </Select>
                    </label>

                    <label className="space-y-1.5 text-[12.5px]">
                      <span className="text-[var(--text-secondary)]">Voice</span>
                      <Select
                        value={voiceSettings.tts_voice ?? ""}
                        onChange={(e) => void patchVoice({ tts_voice: e.target.value || null })}
                        className="w-full"
                      >
                        <option value="">Default system voice</option>
                        {ttsVoices.map((v) => (
                          <option key={v.name} value={v.name}>
                            {v.name} ({v.language})
                          </option>
                        ))}
                      </Select>
                    </label>
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => {
                        void alphaIpc.voiceSpeak("ALPHA CODE voice output is ready.");
                      }}
                    >
                      <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
                      Test voice
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        void alphaIpc.voiceStopSpeaking();
                      }}
                    >
                      <VolumeX className="h-3.5 w-3.5" aria-hidden="true" />
                      Stop audio
                    </Button>
                  </div>

                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                    <label className="space-y-1 text-[12px]">
                      <span className="flex justify-between text-[var(--text-secondary)]">
                        <span>Speech speed</span>
                        <span className="font-mono text-[var(--text-primary)]">{voiceSettings.speech_rate.toFixed(1)}x</span>
                      </span>
                      <input
                        type="range"
                        min={0.5}
                        max={2.0}
                        step={0.1}
                        value={voiceSettings.speech_rate}
                        onChange={(e) => void patchVoice({ speech_rate: Number(e.target.value) })}
                        className="w-full accent-[var(--text-primary)]"
                      />
                    </label>
                    <label className="space-y-1 text-[12px]">
                      <span className="flex justify-between text-[var(--text-secondary)]">
                        <span>Output volume</span>
                        <span className="font-mono text-[var(--text-primary)]">{Math.round(voiceSettings.volume * 100)}%</span>
                      </span>
                      <input
                        type="range"
                        min={0}
                        max={1}
                        step={0.05}
                        value={voiceSettings.volume}
                        onChange={(e) => void patchVoice({ volume: Number(e.target.value) })}
                        className="w-full accent-[var(--text-primary)]"
                      />
                    </label>
                    <label className="space-y-1 text-[12px]">
                      <span className="flex justify-between text-[var(--text-secondary)]">
                        <span>VAD sensitivity</span>
                        <span className="font-mono text-[var(--text-primary)]">{Math.round(voiceSettings.vad_sensitivity * 100)}%</span>
                      </span>
                      <input
                        type="range"
                        min={0.05}
                        max={0.95}
                        step={0.05}
                        value={voiceSettings.vad_sensitivity}
                        onChange={(e) => void patchVoice({ vad_sensitivity: Number(e.target.value) })}
                        className="w-full accent-[var(--text-primary)]"
                      />
                    </label>
                  </div>

                  <div className="space-y-3 border-t border-[var(--border-subtle)] pt-4">
                    <ToggleSwitch
                      checked={voiceSettings.auto_submit}
                      onChange={(v) => void patchVoice({ auto_submit: v })}
                      label="Auto-submit voice commands"
                      description="Off by default — dictated text stays editable in the composer before sending."
                    />
                    <ToggleSwitch
                      checked={voiceSettings.hands_free_enabled}
                      onChange={(v) => void patchVoice({ hands_free_enabled: v })}
                      label="Hands-free conversation mode"
                      description="Uses Voice Activity Detection to end utterances automatically when enabled."
                    />
                    <ToggleSwitch
                      checked={voiceSettings.wake_word_enabled}
                      onChange={(v) => void patchVoice({ wake_word_enabled: v })}
                      label="Wake word (opt-in, local only)"
                      description="Never sends background audio to cloud providers. May increase laptop battery usage."
                    />
                    {voiceSettings.wake_word_enabled && (
                      <label className="block max-w-xs space-y-1 text-[12px]">
                        <span className="text-[var(--text-secondary)]">Wake phrase</span>
                        <Input
                          value={voiceSettings.wake_phrase}
                          onChange={(e) => void patchVoice({ wake_phrase: e.target.value })}
                          placeholder="Hey Alpha"
                        />
                      </label>
                    )}
                  </div>

                  <div className="border-t border-[var(--border-subtle)] pt-4">
                    <button
                      type="button"
                      onClick={() => setVoiceAdvanced((v) => !v)}
                      className="text-[12.5px] font-medium text-[var(--text-primary)] hover:underline cursor-pointer"
                    >
                      {voiceAdvanced ? "Hide advanced voice settings" : "Show advanced voice settings"}
                    </button>
                    {voiceAdvanced && (
                      <div className="mt-3 space-y-3">
                        <label className="block space-y-1 text-[12px]">
                          <span className="text-[var(--text-secondary)]">Privacy mode</span>
                          <Select
                            value={voiceSettings.privacy_mode}
                            onChange={(e) => void patchVoice({ privacy_mode: e.target.value })}
                          >
                            <option value="local_only">Local only (block non-loopback cloud STT)</option>
                            <option value="allow_cloud">Allow configured cloud STT endpoint</option>
                          </Select>
                        </label>
                        <label className="block space-y-1 text-[12px]">
                          <span className="text-[var(--text-secondary)]">Custom HTTP STT endpoint</span>
                          <Input
                            value={voiceSettings.stt_endpoint}
                            onChange={(e) => void patchVoice({ stt_endpoint: e.target.value })}
                            placeholder="http://127.0.0.1:8080/v1/audio/transcriptions"
                          />
                        </label>
                        <p className="text-[11.5px] text-[var(--text-tertiary)]">
                          Push-to-Talk global shortcut: <code className="font-mono">{voiceSettings.ptt_shortcut}</code>. Password managers and payment windows are blocked automatically.
                        </p>
                      </div>
                    )}
                  </div>
                </>
              )}
            </div>
          )}

          {section === "accounts" && (
            <>
              <div>
                <h2 className="type-section">Accounts</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  ALPHA CODE reuses existing CLI sign-ins without exposing stored tokens to the interface.
                </p>
              </div>
              <p className="border-y border-[var(--border-subtle)] py-4 text-[13px] text-[var(--text-secondary)]">
                Manage OAuth logins via <code className="font-mono text-[var(--text-primary)]">alpha login</code> or{" "}
                <code className="font-mono text-[var(--text-primary)]">alpha account status</code>.
              </p>
              <div className="pt-2">
                <Button size="sm" variant="secondary" onClick={() => setSection("providers")}>
                  <KeyRound className="h-3.5 w-3.5" aria-hidden="true" />
                  Manage API keys in Models &amp; providers
                </Button>
              </div>
            </>
          )}

          {section === "mcp" && (
            <>
              <div>
                <h2 className="type-section">MCP integrations</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  External tool servers configured in <code className="font-mono">~/.alpha/mcp.json</code>. Authorization headers are redacted.
                </p>
              </div>

              {(settings?.mcp_servers ?? []).length === 0 ? (
                <p className="border-y border-[var(--border-subtle)] py-4 text-[13px] text-[var(--text-tertiary)]">
                  No MCP servers configured.
                </p>
              ) : (
                <div className="space-y-2">
                  <ul className="border-t border-[var(--border-subtle)]">
                    {settings?.mcp_servers.map((m) => (
                      <li key={m.name}>
                        <SwipeRow
                          label={`MCP server ${m.name}`}
                          height={54}
                          radius={0}
                          disabled={removingMcpName === m.name}
                          actions={[{ id: "remove", label: "Remove", dismiss: true }]}
                          onCommit={() => handleRemoveMcp(m.name)}
                        >
                          <div className="flex w-full items-center justify-between gap-2 min-w-0">
                            <div className="min-w-0">
                              <p className="truncate text-[13px] font-medium text-[var(--text-primary)]">{m.name}</p>
                              <p className="truncate font-mono text-[11px] text-[var(--text-tertiary)]">
                                {m.transport} · {m.target_label}
                              </p>
                            </div>
                            <button
                              type="button"
                              disabled={removingMcpName === m.name}
                              onClick={() => void handleRemoveMcp(m.name).catch(() => {})}
                              aria-label={`Remove ${m.name}`}
                              className="shrink-0 rounded p-1.5 text-[var(--text-tertiary)] hover:bg-[var(--error-soft)] hover:text-[var(--text-primary)] disabled:opacity-45 disabled:pointer-events-none cursor-pointer"
                            >
                              <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                            </button>
                          </div>
                        </SwipeRow>
                      </li>
                    ))}
                  </ul>
                  <p className="text-[11.5px] text-[var(--text-tertiary)]">
                    Drag a row left (or press ArrowLeft) to reveal Remove, or click the remove button.
                  </p>
                </div>
              )}

              <form onSubmit={handleAddMcp} className="flex flex-wrap gap-2 pt-2">
                <Input
                  value={mcpName}
                  onChange={(e) => setMcpName(e.target.value)}
                  placeholder="Server name"
                  className="w-36"
                />
                <Select value={mcpTransport} onChange={(e) => setMcpTransport(e.target.value)}>
                  <option value="stdio">Local command</option>
                  <option value="http">Remote HTTP</option>
                </Select>
                <Input
                  value={mcpTarget}
                  onChange={(e) => setMcpTarget(e.target.value)}
                  placeholder={mcpTransport === "http" ? "https://mcp.example.com/mcp" : "npx -y @org/mcp-server"}
                  className="flex-1 min-w-[200px]"
                />
                <Button type="submit" variant="primary" disabled={saving || !mcpName.trim() || !mcpTarget.trim()}>
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  Add
                </Button>
              </form>
            </>
          )}

          {section === "agents" && (
            <>
              <div>
                <h2 className="type-section">Agent limits</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Keep parallel execution bounded and predictable.
                </p>
              </div>
              <div className="grid grid-cols-1 gap-4 border-t border-[var(--border-subtle)] pt-5 sm:grid-cols-2">
                <div>
                  <label className="mb-1.5 block text-[12px] text-[var(--text-secondary)]">
                    Max concurrent agents
                  </label>
                  <Input
                    type="number"
                    min={1}
                    max={64}
                    value={settings?.swarm_max_concurrent_agents ?? 8}
                    onChange={(e) =>
                      void updateSetting({ swarm_max_concurrent_agents: Number(e.target.value) || 8 })
                    }
                  />
                </div>
                <div>
                  <label className="mb-1.5 block text-[12px] text-[var(--text-secondary)]">
                    Max delegation depth
                  </label>
                  <Input
                    type="number"
                    min={1}
                    max={5}
                    value={settings?.swarm_max_delegation_depth ?? 2}
                    onChange={(e) =>
                      void updateSetting({ swarm_max_delegation_depth: Number(e.target.value) || 2 })
                    }
                  />
                </div>
              </div>
              <ExternalAgentsSection />
            </>
          )}

          {section === "permissions" && (
            <>
              <div>
                <h2 className="type-section">Desktop permissions</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Safety safeguards for ALPHA VISION desktop automation.
                </p>
              </div>
              <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                <ToggleSwitch
                  checked={settings?.vision_require_approval ?? true}
                  onChange={(v) => void updateSetting({ vision_require_approval: v })}
                  label="Require approval for sensitive actions"
                  description="Pause before destructive clicks, typing, or system shortcuts."
                />
                <ToggleSwitch
                  checked={settings?.vision_local_only ?? true}
                  onChange={(v) => void updateSetting({ vision_local_only: v })}
                  label="Keep screenshots on this computer only"
                  description="Restrict image routing to local loopback endpoints."
                />
                <ToggleSwitch
                  checked={settings?.vision_mic_allowed ?? false}
                  onChange={(v) => void updateSetting({ vision_mic_allowed: v })}
                  label="Allow microphone access when toggled"
                  description="Displays a live indicator while streaming."
                />
              </div>
            </>
          )}

          {section === "privacy" && (
            <>
              <div>
                <h2 className="type-section">Privacy</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Control diagnostic telemetry and local visibility.
                </p>
              </div>
              <div className="border-y border-[var(--border-subtle)] py-2">
                <ToggleSwitch
                  checked={settings?.telemetry_enabled ?? false}
                  onChange={(v) => void updateSetting({ telemetry_enabled: v })}
                  label="Share anonymous product telemetry"
                  description="Never sends source code, prompts, API keys, or transcripts."
                />
              </div>
            </>
          )}

          {section === "resources" && (
            <>
              <div>
                <h2 className="type-section">Resource limits</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Tuned for responsive performance on 16 GB RAM laptops.
                </p>
              </div>
              <div className="space-y-4 border-t border-[var(--border-subtle)] pt-5">
                <div>
                  <label className="mb-1.5 block text-[12px] text-[var(--text-secondary)]">
                    Default token budget per agent
                  </label>
                  <Input
                    type="number"
                    min={10000}
                    step={10000}
                    value={settings?.swarm_default_token_budget ?? 200000}
                    onChange={(e) =>
                      void updateSetting({ swarm_default_token_budget: Number(e.target.value) || 200000 })
                    }
                  />
                </div>
                {overview?.total_memory_gb != null && (
                  <p className="font-mono text-[11.5px] text-[var(--text-tertiary)]">
                    System RAM: {overview.available_memory_gb?.toFixed(1) ?? "—"} GB free / {overview.total_memory_gb.toFixed(1)} GB total
                  </p>
                )}
              </div>
            </>
          )}

          {section === "advanced" && (
            <>
              <div>
                <h2 className="type-section">Advanced CLI</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  The terminal UI and CLI remain available as companion interfaces.
                </p>
              </div>
              <dl className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)] font-mono text-[12px]">
                <div className="flex justify-between gap-4 py-2.5">
                  <dt className="text-[var(--text-secondary)]">Interactive TUI</dt>
                  <dd className="text-[var(--text-primary)]">alpha</dd>
                </div>
                <div className="flex justify-between gap-4 py-2.5">
                  <dt className="text-[var(--text-secondary)]">Daemon server</dt>
                  <dd className="text-[var(--text-primary)]">alpha serve</dd>
                </div>
                <div className="flex justify-between gap-4 py-2.5">
                  <dt className="text-[var(--text-secondary)]">Vision console</dt>
                  <dd className="text-[var(--text-primary)]">
                    alpha vision ui --bind {settings?.vision_bind_addr ?? "127.0.0.1:8791"}
                  </dd>
                </div>
                <div className="flex justify-between gap-4 py-2.5">
                  <dt className="text-[var(--text-secondary)]">Vision MCP</dt>
                  <dd className="text-[var(--text-primary)]">alpha vision mcp</dd>
                </div>
                <div className="flex justify-between gap-4 py-2.5">
                  <dt className="text-[var(--text-secondary)]">Runtime binary</dt>
                  <dd className="text-[var(--text-primary)]">{overview?.alpha_binary_path ?? "not on PATH"}</dd>
                </div>
              </dl>
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  void alphaIpc.startDaemon().then((r) =>
                    pushToast({
                      title: r.ok ? "Daemon started" : "Could not start daemon",
                      description: r.message,
                      tone: r.ok ? "success" : "warning",
                    })
                  )
                }
              >
                Start background daemon
              </Button>

              <div className="border-t border-[var(--border-subtle)] pt-5 space-y-2.5">
                <h3 className="type-eyebrow">Keyboard shortcuts</h3>
                <dl className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)] text-[12px]">
                  <div className="flex justify-between py-2"><dt className="text-[var(--text-secondary)]">Floating Command Bar</dt><dd className="font-mono text-[var(--text-primary)]">Ctrl+Shift+Space</dd></div>
                  <div className="flex justify-between py-2"><dt className="text-[var(--text-secondary)]">Push-to-Talk Voice</dt><dd className="font-mono text-[var(--text-primary)]">Ctrl+Alt+Space</dd></div>
                  <div className="flex justify-between py-2"><dt className="text-[var(--text-secondary)]">Emergency Stop (active automation)</dt><dd className="font-mono text-[var(--text-primary)]">Esc</dd></div>
                  <div className="flex justify-between py-2"><dt className="text-[var(--text-secondary)]">Command Palette</dt><dd className="font-mono text-[var(--text-primary)]">Ctrl+K</dd></div>
                  <div className="flex justify-between py-2"><dt className="text-[var(--text-secondary)]">Toggle Sidebar</dt><dd className="font-mono text-[var(--text-primary)]">Ctrl+B</dd></div>
                  <div className="flex justify-between py-2"><dt className="text-[var(--text-secondary)]">Toggle Inspector</dt><dd className="font-mono text-[var(--text-primary)]">Ctrl+I</dd></div>
                </dl>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
