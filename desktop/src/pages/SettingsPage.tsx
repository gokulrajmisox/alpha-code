import { useState } from "react";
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
import { Button, Input, PageHeader, Panel, Select, StatusBadge, ToggleSwitch } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import { useTheme } from "../lib/theme";
import type { SaveSettingsInput, ThemeMode } from "../lib/types";
import { cn } from "../lib/utils";

type SettingsSection =
  | "general"
  | "appearance"
  | "providers"
  | "accounts"
  | "mcp"
  | "agents"
  | "permissions"
  | "privacy"
  | "resources"
  | "advanced";

const SECTIONS: { id: SettingsSection; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: "general", label: "General", icon: Sliders },
  { id: "appearance", label: "Appearance", icon: Palette },
  { id: "providers", label: "Models & providers", icon: Cpu },
  { id: "accounts", label: "Accounts", icon: UserCheck },
  { id: "mcp", label: "MCP integrations", icon: Plug },
  { id: "agents", label: "Agent configuration", icon: Bot },
  { id: "permissions", label: "Desktop permissions", icon: Eye },
  { id: "privacy", label: "Privacy", icon: Shield },
  { id: "resources", label: "Resource limits", icon: Sliders },
  { id: "advanced", label: "Advanced developer", icon: Terminal },
];

export default function SettingsPage() {
  const { settings, overview, refreshSettings, refreshAll, pushToast } = useAppStore();
  const { mode, setMode } = useTheme();
  const [section, setSection] = useState<SettingsSection>("general");
  const [saving, setSaving] = useState(false);

  // Write-only API key inputs (cleared immediately after save; never displayed back).
  const [keyProvider, setKeyProvider] = useState("openai");
  const [apiKeyDraft, setApiKeyDraft] = useState("");

  // Add MCP server inputs
  const [mcpName, setMcpName] = useState("");
  const [mcpTransport, setMcpTransport] = useState("stdio");
  const [mcpTarget, setMcpTarget] = useState("");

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
      pushToast({ title: res.ok ? "Credential stored" : "Could not store key", description: res.message, tone: res.ok ? "success" : "error" });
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
    <div className="mx-auto max-w-6xl px-6 py-8">
      <PageHeader
        eyebrow="Preferences"
        title="Settings"
        description="Configure appearance, providers, integrations, desktop permissions, and advanced runtime options."
      />

      <div className="grid grid-cols-1 gap-6 md:grid-cols-[220px_1fr]">
        <nav aria-label="Settings sections" className="space-y-0.5">
          {SECTIONS.map((s) => {
            const Icon = s.icon;
            const active = section === s.id;
            return (
              <button
                key={s.id}
                type="button"
                onClick={() => setSection(s.id)}
                className={cn(
                  "flex w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-3 py-2 text-left text-[13px] font-medium transition-colors cursor-pointer",
                  active
                    ? "bg-[var(--bg-active)] text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                <Icon className={cn("h-4 w-4 shrink-0", active ? "text-[var(--accent)]" : "text-[var(--text-tertiary)]")} aria-hidden="true" />
                <span className="truncate">{s.label}</span>
              </button>
            );
          })}
        </nav>

        <Panel className="p-6 space-y-5">
          {section === "general" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">General</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">Everyday workspace defaults.</p>
              </div>
              <ToggleSwitch
                checked={settings?.auto_open_last_project ?? true}
                onChange={(v) => void updateSetting({ auto_open_last_project: v })}
                label="Remember last active workspace"
                description="Highlight your most recently used project in the sidebar."
                disabled={saving}
              />
              <div className="border-t border-[var(--border-subtle)] pt-4 text-[12.5px] text-[var(--text-secondary)] space-y-1">
                <p>Config file: <code className="font-mono text-[var(--text-primary)]">{settings?.config_path ?? "~/.alpha/config.toml"}</code></p>
                <p>MCP config: <code className="font-mono text-[var(--text-primary)]">{settings?.mcp_config_path ?? "~/.alpha/mcp.json"}</code></p>
              </div>
            </>
          )}

          {section === "appearance" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Appearance</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Both themes are tuned independently for contrast, clarity, and low eye strain.
                </p>
              </div>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                {(["dark", "light", "system"] as ThemeMode[]).map((opt) => (
                  <button
                    key={opt}
                    type="button"
                    onClick={() => {
                      setMode(opt);
                      void updateSetting({ theme: opt });
                    }}
                    className={cn(
                      "rounded-[var(--radius-md)] border p-4 text-left transition-colors cursor-pointer",
                      mode === opt
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                        : "border-[var(--border)] bg-[var(--bg-elevated)] hover:border-[var(--border-strong)]"
                    )}
                  >
                    <Monitor className="mb-2 h-4 w-4 text-[var(--text-secondary)]" aria-hidden="true" />
                    <p className="text-[13.5px] font-medium capitalize text-[var(--text-primary)]">{opt}</p>
                    <p className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                      {opt === "dark" ? "Obsidian #090A0C" : opt === "light" ? "Ivory #F3F3EF" : "Match OS setting"}
                    </p>
                  </button>
                ))}
              </div>
              <ToggleSwitch
                checked={settings?.reduce_motion_override ?? false}
                onChange={(v) => void updateSetting({ reduce_motion_override: v })}
                label="Prefer minimal motion"
                description="Works alongside your operating system reduced-motion preference."
                disabled={saving}
              />
            </>
          )}

          {section === "providers" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Models & providers</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Guided provider setup. API keys are write-only and are never displayed again after saving.
                </p>
              </div>

              <div className="space-y-2">
                {(settings?.providers ?? []).length === 0 ? (
                  <p className="text-[13px] text-[var(--text-tertiary)]">
                    Connect through the desktop shell to detect configured providers.
                  </p>
                ) : (
                  settings?.providers.map((p) => (
                    <div
                      key={p.id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] px-3.5 py-2.5"
                    >
                      <div className="min-w-0">
                        <p className="text-[13px] font-medium text-[var(--text-primary)]">{p.name}</p>
                        <p className="text-[11.5px] text-[var(--text-secondary)]">{p.description}</p>
                      </div>
                      <StatusBadge tone={p.configured ? "success" : "neutral"}>
                        {p.configured ? "Configured" : p.local ? "Local" : "Not configured"}
                      </StatusBadge>
                    </div>
                  ))
                )}
              </div>

              <form onSubmit={handleSaveKey} className="space-y-3 border-t border-[var(--border-subtle)] pt-4">
                <div className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
                  <KeyRound className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
                  <span>Add or replace an API key (write-only)</span>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Select value={keyProvider} onChange={(e) => setKeyProvider(e.target.value)}>
                    <option value="anthropic">Anthropic</option>
                    <option value="openai">OpenAI</option>
                    <option value="gemini">Google Gemini</option>
                    <option value="openrouter">OpenRouter</option>
                    <option value="deepseek">DeepSeek</option>
                  </Select>
                  <Input
                    type="password"
                    autoComplete="off"
                    value={apiKeyDraft}
                    onChange={(e) => setApiKeyDraft(e.target.value)}
                    placeholder="Paste API key — never echoed back"
                    className="flex-1 min-w-[220px]"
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
                    />
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">
                      Local preview of your unsaved draft only. Masking is not encryption — saved keys stay write-only and are never read back.
                    </p>
                  </div>
                )}
              </form>
            </>
          )}

          {section === "accounts" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Accounts</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  ALPHA CODE reuses your existing local CLI sign-ins without exposing stored tokens to the UI.
                </p>
              </div>
              <Panel className="bg-[var(--bg-elevated)] p-4 text-[13px] text-[var(--text-secondary)]">
                To manage browser-based OAuth logins, run <code className="font-mono text-[var(--text-primary)]">alpha login</code> or <code className="font-mono text-[var(--text-primary)]">alpha account status</code> in your shell.
              </Panel>
            </>
          )}

          {section === "mcp" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">MCP integrations</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Connect external tool servers in plain terms. Authorization headers are redacted automatically.
                </p>
              </div>

              {(settings?.mcp_servers ?? []).length === 0 ? (
                <p className="text-[13px] text-[var(--text-tertiary)]">No MCP servers configured in ~/.alpha/mcp.json.</p>
              ) : (
                <div className="space-y-2">
                  <ul className="space-y-2">
                    {settings?.mcp_servers.map((m) => (
                      <li key={m.name}>
                        <SwipeRow
                          label={`MCP server ${m.name}`}
                          height={58}
                          radius={8}
                          actions={[{ id: "remove", label: "Remove", dismiss: true }]}
                          onCommit={() =>
                            void alphaIpc
                              .removeMcpServer(m.name)
                              .then(() => refreshSettings())
                              .then(() => pushToast({ title: `Removed ${m.name}`, tone: "info" }))
                              .catch((err) =>
                                pushToast({ title: "Could not remove MCP server", description: String(err), tone: "error" })
                              )
                          }
                        >
                          <div className="flex w-full items-center justify-between gap-2 min-w-0">
                            <div className="min-w-0">
                              <p className="truncate text-[13px] font-medium text-[var(--text-primary)]">{m.name}</p>
                              <p className="truncate font-mono text-[11.5px] text-[var(--text-tertiary)]">
                                {m.transport} · {m.target_label}
                              </p>
                            </div>
                            <button
                              type="button"
                              onClick={() =>
                                void alphaIpc
                                  .removeMcpServer(m.name)
                                  .then(() => refreshSettings())
                                  .then(() => pushToast({ title: `Removed ${m.name}`, tone: "info" }))
                                  .catch((err) =>
                                    pushToast({ title: "Could not remove MCP server", description: String(err), tone: "error" })
                                  )
                              }
                              aria-label={`Remove ${m.name}`}
                              className="shrink-0 rounded p-1.5 text-[var(--text-tertiary)] hover:bg-[var(--error-soft)] hover:text-[var(--text-primary)] cursor-pointer"
                            >
                              <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                            </button>
                          </div>
                        </SwipeRow>
                      </li>
                    ))}
                  </ul>
                  <p className="text-[11.5px] text-[var(--text-tertiary)]">
                    Tip: Drag a row left (or press ArrowLeft) to reveal Remove, or click the remove button.
                  </p>
                </div>
              )}

              <form onSubmit={handleAddMcp} className="flex flex-wrap gap-2 border-t border-[var(--border-subtle)] pt-4">
                <Input
                  value={mcpName}
                  onChange={(e) => setMcpName(e.target.value)}
                  placeholder="Server name"
                  className="w-40"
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
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Agent configuration</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Keep parallel work bounded and easy to supervise.
                </p>
              </div>
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <div>
                  <label className="mb-1 block text-[12.5px] font-medium text-[var(--text-secondary)]">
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
                  <label className="mb-1 block text-[12.5px] font-medium text-[var(--text-secondary)]">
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
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Desktop permissions</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Human-first safeguards for ALPHA VISION desktop automation.
                </p>
              </div>
              <ToggleSwitch
                checked={settings?.vision_require_approval ?? true}
                onChange={(v) => void updateSetting({ vision_require_approval: v })}
                label="Require approval for sensitive actions"
                description="Pause before destructive clicks, typing, or system-level shortcuts."
              />
              <ToggleSwitch
                checked={settings?.vision_local_only ?? true}
                onChange={(v) => void updateSetting({ vision_local_only: v })}
                label="Keep screenshots on this computer only"
                description="Restrict ALPHA VISION image routing to local loopback endpoints such as Ollama."
              />
              <ToggleSwitch
                checked={settings?.vision_mic_allowed ?? false}
                onChange={(v) => void updateSetting({ vision_mic_allowed: v })}
                label="Allow microphone access when toggled"
                description="Always shows a live indicator while streaming."
              />
            </>
          )}

          {section === "privacy" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Privacy</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Control diagnostic telemetry and local data visibility.
                </p>
              </div>
              <ToggleSwitch
                checked={settings?.telemetry_enabled ?? false}
                onChange={(v) => void updateSetting({ telemetry_enabled: v })}
                label="Share anonymous product telemetry"
                description="Never sends source code, prompts, API keys, or conversation transcripts."
              />
            </>
          )}

          {section === "resources" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Resource limits</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Keep ALPHA CODE responsive on 16 GB RAM laptops.
                </p>
              </div>
              <div>
                <label className="mb-1 block text-[12.5px] font-medium text-[var(--text-secondary)]">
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
                <p className="text-[12.5px] text-[var(--text-secondary)]">
                  System RAM: {overview.available_memory_gb?.toFixed(1) ?? "—"} GB available of {overview.total_memory_gb.toFixed(1)} GB
                </p>
              )}
            </>
          )}

          {section === "advanced" && (
            <>
              <div>
                <h2 className="text-[16px] font-medium text-[var(--text-primary)]">Advanced developer settings</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  The CLI and terminal UI remain fully available as power-user interfaces.
                </p>
              </div>
              <div className="space-y-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] p-4 font-mono text-[12px] text-[var(--text-secondary)]">
                <p>Interactive TUI: <span className="text-[var(--text-primary)]">alpha</span></p>
                <p>Daemon server: <span className="text-[var(--text-primary)]">alpha serve</span></p>
                <p>Vision HTTP console: <span className="text-[var(--text-primary)]">alpha vision ui --bind {settings?.vision_bind_addr ?? "127.0.0.1:8791"}</span></p>
                <p>Vision MCP server: <span className="text-[var(--text-primary)]">alpha vision mcp</span></p>
                <p>Runtime binary: <span className="text-[var(--text-primary)]">{overview?.alpha_binary_path ?? "not detected on PATH"}</span></p>
              </div>
              <div className="flex gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() =>
                    void alphaIpc.startDaemon().then((r) =>
                      pushToast({ title: r.ok ? "Daemon started" : "Could not start daemon", description: r.message, tone: r.ok ? "success" : "warning" })
                    )
                  }
                >
                  Start background daemon
                </Button>
              </div>
            </>
          )}
        </Panel>
      </div>
    </div>
  );
}
