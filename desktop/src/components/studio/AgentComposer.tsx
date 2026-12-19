import { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowDown,
  ArrowUp,
  Plus,
  Save,
  Trash2,
  Users,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { AgentRoleProfile, ProviderRegistryEntry } from "../../lib/types";
import { cn } from "../../lib/utils";
import { Button, Input, Select, StatusBadge } from "../ui";
import { STUDIO_EASE } from "./motionTokens";

const ROLE_PRESETS = [
  { role: "planner", name: "Planner", tools: ["read_file", "plan"] },
  { role: "research", name: "Researcher", tools: ["read_file", "search"] },
  { role: "developer", name: "Coder", tools: ["read_file", "edit_file", "run_tests"] },
  { role: "reviewer", name: "Reviewer", tools: ["read_file", "git_diff"] },
  { role: "tester", name: "Tester", tools: ["read_file", "run_tests"] },
  { role: "debugger", name: "Debugger", tools: ["read_file", "search", "edit_file", "run_tests"] },
];

const TOOL_CHOICES = [
  "read_file",
  "search",
  "edit_file",
  "git_diff",
  "run_tests",
  "plan",
  "vision_observe",
  "vision_act_gated",
];

const EXECUTION_STYLE_KEY = "alpha-studio-team-mode-v1";
const TEAM_ORDER_KEY = "alpha-studio-team-order-v1";

function applySavedOrder(list: AgentRoleProfile[]): AgentRoleProfile[] {
  try {
    const raw = window.localStorage.getItem(TEAM_ORDER_KEY);
    if (!raw) return list;
    const ids = JSON.parse(raw) as string[];
    if (!Array.isArray(ids)) return list;
    const rank = new Map(ids.map((id, i) => [id, i]));
    return list.slice().sort((a, b) => (rank.get(a.id) ?? 999) - (rank.get(b.id) ?? 999));
  } catch {
    return list;
  }
}

export interface AgentComposerProps {
  onToast: (t: { title: string; description?: string; tone: "success" | "warning" | "error" | "info" }) => void;
  className?: string;
}

/**
 * Creative team-building studio backed by real `desktop-agent-profiles.json` IPC.
 * Clearly distinguishes persisted team blueprints from live daemon swarm sessions.
 */
export function AgentComposer({ onToast, className }: AgentComposerProps) {
  const reduced = useReducedMotion();
  const [profiles, setProfiles] = useState<AgentRoleProfile[]>([]);
  const [providers, setProviders] = useState<ProviderRegistryEntry[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<AgentRoleProfile | null>(null);
  const [saving, setSaving] = useState(false);
  const [teamFlow, setTeamFlow] = useState<"sequential" | "parallel">(() => {
    try {
      const raw = window.localStorage.getItem(EXECUTION_STYLE_KEY);
      return raw === "parallel" ? "parallel" : "sequential";
    } catch {
      return "sequential";
    }
  });

  useEffect(() => {
    try {
      window.localStorage.setItem(EXECUTION_STYLE_KEY, teamFlow);
    } catch {
      // ignore
    }
  }, [teamFlow]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    void Promise.all([alphaIpc.listAgentProfiles(), alphaIpc.listProvidersRegistry()])
      .then(([pList, reg]) => {
        if (cancelled) return;
        const ordered = applySavedOrder(pList);
        setProfiles(ordered);
        setProviders(reg);
        if (ordered.length > 0 && !selectedId) {
          setSelectedId(ordered[0].id);
          setDraft({ ...ordered[0] });
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selectProfile = (p: AgentRoleProfile) => {
    setSelectedId(p.id);
    setDraft({ ...p, tool_permissions: [...p.tool_permissions], mcp_permissions: [...p.mcp_permissions], fallback_models: [...p.fallback_models] });
  };

  const addPreset = (preset?: (typeof ROLE_PRESETS)[number]) => {
    const baseRole = preset?.role ?? "developer";
    const id = `${baseRole}-${Date.now().toString(36).slice(-4)}`;
    const firstReady = providers.find((p) => p.configured || p.local) ?? providers[0];
    const created: AgentRoleProfile = {
      id,
      name: preset?.name ?? "Custom Agent",
      role: baseRole,
      provider: firstReady?.id ?? "ollama",
      model: firstReady?.default_model ?? "qwen2.5-coder",
      api_key_ref: null,
      temperature: 0.2,
      context_budget: 64000,
      output_budget: 4096,
      tool_permissions: preset ? [...preset.tools] : ["read_file"],
      mcp_permissions: [],
      max_retries: 2,
      fallback_models: [],
    };
    setSelectedId(id);
    setDraft(created);
  };

  const moveProfile = (index: number, dir: -1 | 1) => {
    const nextIdx = index + dir;
    if (nextIdx < 0 || nextIdx >= profiles.length) return;
    const copy = profiles.slice();
    const [item] = copy.splice(index, 1);
    copy.splice(nextIdx, 0, item);
    setProfiles(copy);
    try {
      window.localStorage.setItem(TEAM_ORDER_KEY, JSON.stringify(copy.map((x) => x.id)));
    } catch {
      // ignore
    }
  };

  const handleSave = async () => {
    if (!draft || !isTauriRuntime()) return;
    setSaving(true);
    try {
      const updated = await alphaIpc.saveAgentProfile(draft);
      setProfiles(updated);
      const saved = updated.find((p) => p.id === draft.id.trim().toLowerCase().replace(/\s+/g, "-"));
      if (saved) selectProfile(saved);
      onToast({ title: `Saved blueprint: ${draft.name}`, tone: "success" });
    } catch (err) {
      onToast({ title: "Could not save agent blueprint", description: String(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleRemove = async (id: string, name: string) => {
    if (!isTauriRuntime()) return;
    setSaving(true);
    try {
      const updated = await alphaIpc.removeAgentProfile(id);
      setProfiles(updated);
      if (selectedId === id) {
        if (updated.length > 0) selectProfile(updated[0]);
        else {
          setSelectedId(null);
          setDraft(null);
        }
      }
      onToast({ title: `Removed ${name}`, tone: "info" });
    } catch (err) {
      onToast({ title: "Could not remove blueprint", description: String(err), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const toggleTool = (tool: string) => {
    if (!draft) return;
    const exists = draft.tool_permissions.includes(tool);
    setDraft({
      ...draft,
      tool_permissions: exists
        ? draft.tool_permissions.filter((t) => t !== tool)
        : [...draft.tool_permissions, tool],
    });
  };

  return (
    <section
      aria-label="Agent team blueprints"
      className={cn("space-y-4 border-t border-[var(--border)] pt-7", className)}
    >
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <Users className="h-4 w-4 text-[var(--text-primary)]" aria-hidden="true" />
            <h2 className="type-section">Team Assembly</h2>
            <StatusBadge tone="neutral">{profiles.length} blueprints</StatusBadge>
          </div>
          <p className="mt-1 max-w-[60ch] text-[12.5px] text-[var(--text-secondary)]">
            Configure reusable agent roles, models, and tool permissions saved locally to{" "}
            <code className="font-mono text-[11px]">desktop-agent-profiles.json</code>. These blueprints do not fabricate live daemon sessions.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <div
            role="radiogroup"
            aria-label="Execution arrangement"
            className="flex rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] p-0.5 text-[11.5px]"
          >
            {(["sequential", "parallel"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                role="radio"
                aria-checked={teamFlow === mode}
                onClick={() => setTeamFlow(mode)}
                className={cn(
                  "rounded-[var(--radius-xs)] px-2.5 py-1 capitalize transition-colors cursor-pointer",
                  teamFlow === mode
                    ? "bg-[var(--bg-active)] font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {mode}
              </button>
            ))}
          </div>
          <Button size="sm" variant="secondary" disabled={!isTauriRuntime()} onClick={() => addPreset()}>
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            Add role
          </Button>
        </div>
      </div>

      {/* Quick Role Presets */}
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="mr-1 font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
          Presets
        </span>
        {ROLE_PRESETS.map((preset) => (
          <button
            key={preset.role}
            type="button"
            disabled={!isTauriRuntime()}
            onClick={() => addPreset(preset)}
            className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-0.5 text-[11.5px] text-[var(--text-secondary)] hover:border-[var(--border)] hover:text-[var(--text-primary)] disabled:opacity-45 cursor-pointer transition-colors"
          >
            + {preset.name}
          </button>
        ))}
      </div>

      {!isTauriRuntime() ? (
        <p className="border-y border-[var(--border-subtle)] py-4 text-[12.5px] text-[var(--text-tertiary)]">
          Launch inside Tauri Desktop to load and persist agent team blueprints.
        </p>
      ) : (
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1fr)_360px]">
          {/* Ordered Roster */}
          <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
            {profiles.map((p, idx) => {
              const selected = selectedId === p.id;
              return (
                <div
                  key={p.id}
                  className={cn(
                    "relative flex items-center justify-between gap-3 px-2 py-2.5 transition-colors",
                    selected ? "bg-[var(--bg-surface)]" : "hover:bg-[var(--bg-surface)]/60"
                  )}
                >
                  {selected && (
                    <span
                      aria-hidden="true"
                      className="absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full bg-[var(--accent)]"
                    />
                  )}
                  <button
                    type="button"
                    onClick={() => selectProfile(p)}
                    className="min-w-0 flex-1 text-left cursor-pointer"
                  >
                    <div className="flex items-baseline gap-2.5">
                      <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                        {String(idx + 1).padStart(2, "0")}
                      </span>
                      <span className="truncate text-[13.5px] font-medium text-[var(--text-primary)]">
                        {p.name}
                      </span>
                      <span className="font-mono text-[10px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                        {p.role}
                      </span>
                    </div>
                    <p className="mt-0.5 pl-6 truncate font-mono text-[10.5px] text-[var(--text-secondary)]">
                      {p.provider} / {p.model} · {p.tool_permissions.length} tool(s) · temp {p.temperature}
                    </p>
                  </button>

                  <div className="flex shrink-0 items-center gap-0.5">
                    <button
                      type="button"
                      disabled={idx === 0}
                      onClick={() => moveProfile(idx, -1)}
                      aria-label={`Move ${p.name} earlier`}
                      className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-25 cursor-pointer"
                    >
                      <ArrowUp className="h-3 w-3" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      disabled={idx === profiles.length - 1}
                      onClick={() => moveProfile(idx, 1)}
                      aria-label={`Move ${p.name} later`}
                      className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-25 cursor-pointer"
                    >
                      <ArrowDown className="h-3 w-3" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => void handleRemove(p.id, p.name)}
                      aria-label={`Remove ${p.name}`}
                      className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--error-soft)] hover:text-[var(--text-primary)] disabled:opacity-35 cursor-pointer"
                    >
                      <Trash2 className="h-3 w-3" aria-hidden="true" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Contextual Blueprint Inspector */}
          <AnimatePresence mode="wait" initial={false}>
            {draft ? (
              <motion.div
                key={draft.id}
                initial={reduced ? false : { opacity: 0, y: 4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reduced ? undefined : { opacity: 0, y: -4 }}
                transition={{ duration: 0.16, ease: STUDIO_EASE }}
                className="space-y-3 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4"
              >
                <div className="flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                  <span className="type-eyebrow">Configure role</span>
                  <span className="font-mono text-[10px] text-[var(--text-tertiary)]">{draft.id}</span>
                </div>

                <div className="grid grid-cols-2 gap-2.5">
                  <label className="space-y-1 text-[11.5px] text-[var(--text-secondary)]">
                    <span>Name</span>
                    <Input
                      value={draft.name}
                      onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                    />
                  </label>
                  <label className="space-y-1 text-[11.5px] text-[var(--text-secondary)]">
                    <span>Role</span>
                    <Input
                      value={draft.role}
                      onChange={(e) => setDraft({ ...draft, role: e.target.value })}
                    />
                  </label>
                </div>

                <div className="grid grid-cols-2 gap-2.5">
                  <label className="space-y-1 text-[11.5px] text-[var(--text-secondary)]">
                    <span>Provider</span>
                    <Select
                      value={draft.provider}
                      onChange={(e) => {
                        const prov = providers.find((p) => p.id === e.target.value);
                        setDraft({
                          ...draft,
                          provider: e.target.value,
                          model: prov?.default_model || draft.model,
                        });
                      }}
                      className="w-full"
                    >
                      {providers.length > 0 ? (
                        providers.map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.name}
                          </option>
                        ))
                      ) : (
                        <option value={draft.provider}>{draft.provider}</option>
                      )}
                    </Select>
                  </label>
                  <label className="space-y-1 text-[11.5px] text-[var(--text-secondary)]">
                    <span>Model</span>
                    <Input
                      value={draft.model}
                      onChange={(e) => setDraft({ ...draft, model: e.target.value })}
                      className="font-mono text-[12px]"
                    />
                  </label>
                </div>

                <div className="grid grid-cols-2 gap-2.5">
                  <label className="space-y-1 text-[11.5px] text-[var(--text-secondary)]">
                    <span>Temperature</span>
                    <Input
                      type="number"
                      min={0}
                      max={2}
                      step={0.1}
                      value={draft.temperature}
                      onChange={(e) => setDraft({ ...draft, temperature: Number(e.target.value) })}
                    />
                  </label>
                  <label className="space-y-1 text-[11.5px] text-[var(--text-secondary)]">
                    <span>Max retries</span>
                    <Input
                      type="number"
                      min={0}
                      max={5}
                      value={draft.max_retries}
                      onChange={(e) => setDraft({ ...draft, max_retries: Math.max(0, Number(e.target.value) || 0) })}
                    />
                  </label>
                </div>

                <div className="space-y-1.5">
                  <span className="text-[11.5px] text-[var(--text-secondary)]">Tool permissions</span>
                  <div className="flex flex-wrap gap-1.5">
                    {TOOL_CHOICES.map((tool) => {
                      const on = draft.tool_permissions.includes(tool);
                      return (
                        <button
                          key={tool}
                          type="button"
                          onClick={() => toggleTool(tool)}
                          className={cn(
                            "rounded-[var(--radius-xs)] border px-2 py-0.5 font-mono text-[10.5px] transition-colors cursor-pointer",
                            on
                              ? "border-[var(--accent)] bg-[var(--bg-active)] text-[var(--text-primary)]"
                              : "border-[var(--border-subtle)] text-[var(--text-tertiary)] hover:border-[var(--border)]"
                          )}
                        >
                          {tool}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="flex justify-end pt-1">
                  <Button variant="primary" size="sm" disabled={saving} onClick={() => void handleSave()}>
                    <Save className="h-3.5 w-3.5" aria-hidden="true" />
                    {saving ? "Saving…" : "Save blueprint"}
                  </Button>
                </div>
              </motion.div>
            ) : (
              <div className="flex items-center justify-center rounded-[var(--radius-md)] border border-[var(--border-subtle)] p-6 text-[12px] text-[var(--text-tertiary)]">
                Select or add a role blueprint to configure.
              </div>
            )}
          </AnimatePresence>
        </div>
      )}
    </section>
  );
}
