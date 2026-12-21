import { useCallback, useEffect, useState } from "react";
import { Download, Plus, RefreshCw, Terminal, Upload } from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { useDaemonStore } from "../../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { DiscoveredSkill } from "../../lib/types";
import { Button, Input, ToggleSwitch } from "../ui";

export function SharedConfigParityCard() {
  const { pushToast } = useAppStore();
  const { alphaConfig, refreshConfig, patchConfig } = useDaemonStore();
  const [importDraft, setImportDraft] = useState("");
  const [showImport, setShowImport] = useState(false);

  useEffect(() => {
    void refreshConfig();
  }, [refreshConfig]);

  const setToggle = async (section: string, key: string, val: boolean) => {
    const res = await patchConfig([{ section, key, value: val ? "true" : "false" }]);
    if (res) {
      pushToast({ title: `Saved [${section}].${key}`, description: `Updated config.toml to ${val}`, tone: "success" });
    }
  };

  const handleExport = async () => {
    try {
      const bundle = await alphaIpc.exportFullConfig();
      const json = JSON.stringify(bundle, null, 2);
      await navigator.clipboard.writeText(json).catch(() => {});
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "alpha-config-export.json";
      a.click();
      URL.revokeObjectURL(url);
      pushToast({ title: "Exported secret-free config", description: "Downloaded and copied JSON bundle (API keys excluded).", tone: "success" });
    } catch (e) {
      pushToast({ title: "Export failed", description: String(e), tone: "error" });
    }
  };

  const handleImport = async () => {
    try {
      const parsed = JSON.parse(importDraft) as Record<string, unknown>;
      const applied = await alphaIpc.importFullConfig(parsed);
      setImportDraft("");
      setShowImport(false);
      await refreshConfig();
      pushToast({ title: "Config imported", description: applied.join(", ") || "No changes", tone: "success" });
    } catch (e) {
      pushToast({ title: "Import failed", description: String(e), tone: "error" });
    }
  };

  if (!alphaConfig) return null;

  return (
    <div className="mt-6 space-y-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h3 className="text-[13px] font-medium text-[var(--text-primary)]">
            Shared Engine Config (`config.toml`)
          </h3>
          <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{alphaConfig.path}</p>
        </div>
        <div className="flex items-center gap-1.5">
          <Button size="sm" onClick={() => void handleExport()}>
            <Download className="h-3 w-3" /> Export
          </Button>
          <Button size="sm" onClick={() => setShowImport((v) => !v)}>
            <Upload className="h-3 w-3" /> Import
          </Button>
        </div>
      </div>

      <div className="divide-y divide-[var(--border-subtle)]">
        <div className="flex items-center justify-between py-2.5 text-[12.5px]">
          <div>
            <div className="text-[var(--text-primary)]">Shared Memory (`features.memory`)</div>
            <div className="text-[11px] text-[var(--text-tertiary)]">Enable cross-session memory injection and extraction.</div>
          </div>
          <ToggleSwitch checked={alphaConfig.memory} onChange={(v) => void setToggle("features", "memory", v)} label="Shared memory" />
        </div>
        <div className="flex items-center justify-between py-2.5 text-[12.5px]">
          <div>
            <div className="text-[var(--text-primary)]">Multi-Agent Swarm (`features.swarm`)</div>
            <div className="text-[11px] text-[var(--text-tertiary)]">Allow swarm orchestration across TUI and Desktop.</div>
          </div>
          <ToggleSwitch checked={alphaConfig.swarm} onChange={(v) => void setToggle("features", "swarm", v)} label="Multi-agent swarm" />
        </div>
        <div className="flex items-center justify-between py-2.5 text-[12.5px]">
          <div>
            <div className="text-[var(--text-primary)]">Auto-poke Incomplete Todos (`features.auto_poke`)</div>
            <div className="text-[11px] text-[var(--text-tertiary)]">Automatically nudge the model if unfinished todos remain.</div>
          </div>
          <ToggleSwitch checked={alphaConfig.auto_poke} onChange={(v) => void setToggle("features", "auto_poke", v)} label="Auto-poke" />
        </div>
        <div className="flex items-center justify-between py-2.5 text-[12.5px]">
          <div>
            <div className="text-[var(--text-primary)]">Auto-review (`autoreview.enabled`)</div>
            <div className="text-[11px] text-[var(--text-tertiary)]">Run automatic end-of-turn reviewer checks.</div>
          </div>
          <ToggleSwitch checked={alphaConfig.autoreview} onChange={(v) => void setToggle("autoreview", "enabled", v)} label="Auto-review" />
        </div>
        <div className="flex items-center justify-between py-2.5 text-[12.5px]">
          <div>
            <div className="text-[var(--text-primary)]">Auto-judge (`autojudge.enabled`)</div>
            <div className="text-[11px] text-[var(--text-tertiary)]">Verify acceptance criteria before ending a turn.</div>
          </div>
          <ToggleSwitch checked={alphaConfig.autojudge} onChange={(v) => void setToggle("autojudge", "enabled", v)} label="Auto-judge" />
        </div>
        <div className="flex items-center justify-between py-2.5 text-[12.5px]">
          <div>
            <div className="text-[var(--text-primary)]">Anthropic 1h Prompt Cache (`provider.anthropic_cache_ttl_1h`)</div>
            <div className="text-[11px] text-[var(--text-tertiary)]">Keep cached prompts warm for 1 hour (otherwise 5m).</div>
          </div>
          <ToggleSwitch
            checked={alphaConfig.anthropic_cache_ttl_1h}
            onChange={(v) => void setToggle("provider", "anthropic_cache_ttl_1h", v)}
            label="Anthropic 1h prompt cache"
          />
        </div>
      </div>

      {showImport && (
        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
          <textarea
            value={importDraft}
            onChange={(e) => setImportDraft(e.target.value)}
            rows={5}
            placeholder="Paste exported JSON configuration bundle..."
            className="w-full rounded border border-[var(--border-default)] bg-[var(--bg-app)] p-2 font-mono text-[11px] text-[var(--text-primary)]"
          />
          <Button size="sm" variant="primary" onClick={() => void handleImport()} disabled={!importDraft.trim()}>
            Apply import
          </Button>
        </div>
      )}
    </div>
  );
}

export function SkillsAndLoginParityCard() {
  const { activeProjectId, pushToast } = useAppStore();
  const { skills, refreshSkillsAndCommands, accountUsage, refreshUsage, activeDaemonSessionId } = useDaemonStore();
  const [name, setName] = useState("");
  const [scope, setScope] = useState<"global" | "workspace">("global");
  const [content, setContent] = useState("---\nname: my-skill\ndescription: Describe what this skill does\n---\nInstructions here.\n");
  const [editing, setEditing] = useState<DiscoveredSkill | null>(null);
  const [loginBusy, setLoginBusy] = useState<string | null>(null);

  const loadSkill = useCallback(async (sk: DiscoveredSkill) => {
    try {
      const txt = await alphaIpc.readSkillFile(sk.path);
      setEditing(sk);
      setName(sk.name);
      setScope(sk.scope === "workspace" ? "workspace" : "global");
      setContent(txt);
    } catch (e) {
      pushToast({ title: "Could not read skill", description: String(e), tone: "error" });
    }
  }, [pushToast]);

  const handleSaveSkill = async () => {
    if (!name.trim()) return;
    try {
      await alphaIpc.saveSkill({
        projectId: activeProjectId,
        scope,
        name: name.trim(),
        content,
      });
      await refreshSkillsAndCommands(activeProjectId);
      setEditing(null);
      setName("");
      pushToast({ title: "Skill saved", description: `Available as /${name.trim()} in composer & palette.`, tone: "success" });
    } catch (e) {
      pushToast({ title: "Skill save failed", description: String(e), tone: "error" });
    }
  };

  const handleLaunchLogin = async (provider: string) => {
    if (!isTauriRuntime()) return;
    setLoginBusy(provider);
    try {
      const msg = await alphaIpc.launchProviderLogin(provider);
      pushToast({ title: `Official ${provider} login`, description: msg, tone: "info" });
    } catch (e) {
      pushToast({ title: "Login launch failed", description: String(e), tone: "error" });
    } finally {
      setLoginBusy(null);
    }
  };

  return (
    <div className="mt-6 space-y-6">
      <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 space-y-3">
        <div className="flex items-center justify-between">
          <h3 className="text-[13px] font-medium text-[var(--text-primary)]">
            Skills Manager ({skills.length})
          </h3>
          <button
            type="button"
            onClick={() => void refreshSkillsAndCommands(activeProjectId)}
            className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="grid gap-1.5 max-h-40 overflow-y-auto">
          {skills.length === 0 ? (
            <p className="text-[11.5px] text-[var(--text-tertiary)]">
              No `SKILL.md` files discovered yet in `.alpha/skills`, `.agents/skills`, or `~/.alpha/skills`.
            </p>
          ) : (
            skills.map((sk) => (
              <button
                key={sk.path}
                type="button"
                onClick={() => void loadSkill(sk)}
                className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-app)] px-2.5 py-1.5 text-left hover:bg-[var(--bg-hover)] cursor-pointer"
              >
                <div className="min-w-0">
                  <div className="font-mono text-[11.5px] text-[var(--text-primary)]">/{sk.name}</div>
                  <div className="truncate text-[10.5px] text-[var(--text-tertiary)]">{sk.description}</div>
                </div>
                <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">{sk.scope}</span>
              </button>
            ))
          )}
        </div>

        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
          <div className="flex items-center gap-2">
            <Input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={editing ? editing.name : "new-skill-name"}
              className="h-8 flex-1 font-mono text-[12px]"
            />
            <select
              value={scope}
              onChange={(e) => setScope(e.target.value as "global" | "workspace")}
              className="h-8 rounded border border-[var(--border-default)] bg-[var(--bg-app)] px-2 text-[12px] text-[var(--text-primary)]"
            >
              <option value="global">Global</option>
              <option value="workspace">Workspace</option>
            </select>
            <Button size="sm" variant="primary" onClick={() => void handleSaveSkill()} disabled={!name.trim()}>
              <Plus className="h-3 w-3" /> Save
            </Button>
          </div>
          <textarea
            value={content}
            onChange={(e) => setContent(e.target.value)}
            rows={5}
            className="w-full rounded border border-[var(--border-default)] bg-[var(--bg-app)] p-2 font-mono text-[11px] text-[var(--text-primary)]"
          />
        </div>
      </div>

      <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 space-y-3">
        <div className="flex items-center justify-between">
          <h3 className="text-[13px] font-medium text-[var(--text-primary)]">
            Official CLI / OAuth Logins &amp; Live Quotas
          </h3>
          {activeDaemonSessionId && (
            <Button size="sm" onClick={() => void refreshUsage()}>
              <RefreshCw className="h-3 w-3" /> Refresh usage
            </Button>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          {["antigravity", "claude", "openai", "copilot", "gemini"].map((p) => (
            <Button
              key={p}
              size="sm"
              disabled={loginBusy === p}
              onClick={() => void handleLaunchLogin(p)}
            >
              <Terminal className="h-3 w-3" /> Login {p}
            </Button>
          ))}
        </div>
        {accountUsage && (
          <pre className="max-h-40 overflow-auto rounded border border-[var(--border-subtle)] bg-[var(--bg-app)] p-2 font-mono text-[10.5px] text-[var(--text-secondary)]">
            {JSON.stringify(accountUsage, null, 2)}
          </pre>
        )}
      </div>
    </div>
  );
}
