import { useEffect, useState } from "react";
import {
  Bot,
  Cpu,
  Eye,
  KeyRound,
  Monitor,
  Palette,
  Plug,
  Plus,
  Shield,
  Sliders,
  Terminal,
  Trash2,
  UserCheck,
} from "lucide-react";
import { KeyReveal, SwipeRow } from "../components/react-bits";
import { Button, Input, PageHeader, Select, StatusBadge, ToggleSwitch } from "../components/ui";
import { useAppStore, type SettingsSection } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useTheme } from "../lib/theme";
import type { ProviderRegistryEntry, SaveSettingsInput, ThemeMode } from "../lib/types";
import { cn } from "../lib/utils";

const SECTIONS: { id: SettingsSection; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: "general", label: "General", icon: Sliders },
  { id: "appearance", label: "Appearance", icon: Palette },
  { id: "providers", label: "Models & providers", icon: Cpu },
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
  const [registry, setRegistry] = useState<ProviderRegistryEntry[]>([]);
  const [probingId, setProbingId] = useState<string | null>(null);
  const [customId, setCustomId] = useState("");
  const [customName, setCustomName] = useState("");
  const [customUrl, setCustomUrl] = useState("");
  const [customModel, setCustomModel] = useState("");

  useEffect(() => {
    if (section !== "providers" || !isTauriRuntime()) return;
    let cancelled = false;
    void alphaIpc
      .listProvidersRegistry()
      .then((list) => {
        if (!cancelled) setRegistry(list);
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

  const handleSaveKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!apiKeyDraft.trim()) return;
    setSaving(true);
    try {
      const res = await alphaIpc.saveProviderKey(keyProvider, apiKeyDraft.trim());
      setApiKeyDraft("");
      await refreshAll();
      pushToast({
        title: res.ok ? "Credential stored" : "Could not store key",
        description: res.message,
        tone: res.ok ? "success" : "error",
      });
    } catch (err) {
      pushToast({ title: "Could not store key", description: String(err), tone: "error" });
    } finally {
      setSaving(false);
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
                  Strictly monochromatic themes with electric blue reserved for interaction.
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
                  {(registry.length > 0 ? registry : []).map((p) => (
                    <li key={p.id} className="flex flex-wrap items-center justify-between gap-2 py-3">
                      <div className="min-w-0">
                        <p className="text-[13.5px] font-medium text-[var(--text-primary)]">{p.name}</p>
                        <p className="text-[12px] text-[var(--text-secondary)]">{p.description}</p>
                        <p className="mt-1 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          {p.protocol}
                          {p.capabilities.streaming ? " · stream" : ""}
                          {p.capabilities.tool_calling ? " · tools" : ""}
                          {p.capabilities.vision ? " · vision" : ""}
                          {p.capabilities.structured_output ? " · structured" : ""}
                          {p.local ? " · local" : ""}
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={probingId === p.id}
                          onClick={() => void handleProbeProvider(p.id)}
                        >
                          {probingId === p.id ? "Testing…" : "Test"}
                        </Button>
                        <StatusBadge tone={p.configured ? "success" : "neutral"}>
                          {p.configured ? "Configured" : p.local ? "Local" : "Not configured"}
                        </StatusBadge>
                      </div>
                    </li>
                  ))}
                </ul>
              )}

              <form onSubmit={handleSaveKey} className="space-y-3 pt-2">
                <div className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
                  <KeyRound className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />
                  <span>Add or replace API key (write-only)</span>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Select value={keyProvider} onChange={(e) => setKeyProvider(e.target.value)}>
                    <option value="anthropic">Anthropic</option>
                    <option value="openai">OpenAI</option>
                    <option value="gemini">Google Gemini</option>
                    <option value="deepseek">DeepSeek</option>
                    <option value="mistral">Mistral AI</option>
                    <option value="openrouter">OpenRouter</option>
                    <option value="groq">Groq</option>
                    <option value="together">Together AI</option>
                    <option value="fireworks">Fireworks AI</option>
                    {registry.filter((r) => r.custom).map((r) => (
                      <option key={r.id} value={r.id}>{r.name}</option>
                    ))}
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
                    Save key
                  </Button>
                </div>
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
            </>
          )}
        </div>
      </div>
    </div>
  );
}
