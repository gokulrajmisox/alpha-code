import { useCallback, useEffect, useMemo, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Bot,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  FileCode2,
  FolderOpen,
  FolderPlus,
  Loader2,
  Paperclip,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Send,
  Square,
  Users,
  X,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { useDaemonStore } from "../../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { usePermissions } from "../../lib/permissions-store";
import type {
  AgentControlAction,
  AgentRoleProfile,
  ProviderRegistryEntry,
  SwarmTrafficFeed,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { CompactSwarmInspector } from "../CompactSwarmInspector";

interface AgentsWorkspaceProps {
  multiAgent?: boolean;
}

type WizardStep = 1 | 2 | 3 | 4 | 5;
type SwarmRole = "planner" | "developer" | "reviewer" | "tester";

interface DiscoveredModel {
  key: string;
  providerId: string;
  providerName: string;
  modelId: string;
  connected: boolean;
  source: "daemon" | "cli" | "registry";
  recommended?: boolean;
}

const STEPS: { id: WizardStep; num: string; label: string }[] = [
  { id: 1, num: "01", label: "Project" },
  { id: 2, num: "02", label: "Models" },
  { id: 3, num: "03", label: "Swarm" },
  { id: 4, num: "04", label: "Task" },
  { id: 5, num: "05", label: "Launch" },
];

const ALL_ROLES: { id: SwarmRole; label: string; desc: string }[] = [
  { id: "planner", label: "Planner", desc: "Decomposes goals into a clean task graph." },
  { id: "developer", label: "Developer", desc: "Writes and edits source files." },
  { id: "reviewer", label: "Reviewer", desc: "Audits diffs, quality, and edge cases." },
  { id: "tester", label: "Tester", desc: "Runs checks, tests, and verifies outcomes." },
];

const QUICK_EASE = [0.22, 1, 0.36, 1] as const;

function providerMonogram(name: string): string {
  const n = name.toLowerCase();
  if (n.includes("copilot")) return "GH";
  if (n.includes("antigravity") || n === "agy") return "AG";
  if (n.includes("opencode")) return "OC";
  if (n.includes("cline")) return "CL";
  if (n.includes("kilo")) return "KL";
  if (n.includes("kimi")) return "KM";
  if (n.includes("goose")) return "GS";
  if (n.includes("openai") || n.includes("chatgpt") || n.includes("codex")) return "OA";
  if (n.includes("claude") || n.includes("anthropic")) return "AN";
  if (n.includes("gemini") || n.includes("google")) return "GM";
  if (n.includes("ollama")) return "OL";
  if (n.includes("openrouter")) return "OR";
  if (n.includes("deepseek")) return "DS";
  if (n.includes("mistral")) return "MS";
  if (n.includes("groq")) return "GQ";
  return name.slice(0, 2).toUpperCase() || "AI";
}

function prettyProviderName(raw: string): string {
  const lower = raw.toLowerCase();
  if (lower.includes("copilot")) return "GitHub Copilot";
  if (lower.includes("antigravity") || lower === "agy") return "Antigravity";
  if (lower.includes("opencode")) return "OpenCode";
  if (lower.includes("cline")) return "Cline";
  if (lower.includes("kilo")) return "Kilo Code";
  if (lower.includes("kimi")) return "Kimi Code";
  if (lower.includes("goose")) return "Goose";
  if (lower === "openai" || lower.includes("chatgpt")) return "OpenAI / ChatGPT";
  if (lower === "anthropic" || lower.includes("claude")) return "Anthropic Claude";
  if (lower === "gemini" || lower.includes("google")) return "Google Gemini";
  if (lower === "ollama") return "Ollama (Local)";
  return raw;
}

export function AgentsWorkspace(_props: AgentsWorkspaceProps) {
  const {
    agents,
    refreshAgents,
    activeProjectId,
    setActiveProjectId,
    projects,
    refreshProjects,
    activeConversationId,
    settings,
    pushToast,
  } = useAppStore();
  const daemon = useDaemonStore();
  const perms = usePermissions();
  const reducedMotion = Boolean(useReducedMotion());

  // Top-level separation: Configure (5-step wizard) vs Live Swarm Workspace
  const hasActiveRun = perms.swarmRuns.some((r) => r.status === "running" || r.status === "pending");
  const [view, setView] = useState<"wizard" | "live">(hasActiveRun ? "live" : "wizard");
  const [step, setStep] = useState<WizardStep>(1);

  // Step 01: Project
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(activeProjectId);

  // Step 02: Models
  const [modelMode, setModelMode] = useState<"simple" | "advanced">("simple");
  const [modelSearch, setModelSearch] = useState("");
  const [connectedOnly, setConnectedOnly] = useState(false);
  const [simpleModelKey, setSimpleModelKey] = useState<string>("");
  const [roleModelKeys, setRoleModelKeys] = useState<Record<SwarmRole, string>>({
    planner: "",
    developer: "",
    reviewer: "",
    tester: "",
  });

  // Step 03: Swarm Configuration
  const [agentCount, setAgentCount] = useState<number>(3);
  const [assignmentMode, setAssignmentMode] = useState<"auto" | "manual">("auto");
  const [roles, setRoles] = useState<SwarmRole[]>(["planner", "developer", "reviewer"]);
  const [autoreview, setAutoreview] = useState<boolean>(true);
  const [autojudge, setAutojudge] = useState<boolean>(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [maxParallel, setMaxParallel] = useState<number>(2);

  // Step 04: Task
  const [taskPrompt, setTaskPrompt] = useState("");
  const [extraInstructions, setExtraInstructions] = useState("");
  const [extraOpen, setExtraOpen] = useState(false);
  const [attachments, setAttachments] = useState<string[]>([]);

  // Real discovered backend state
  const [registryProviders, setRegistryProviders] = useState<ProviderRegistryEntry[]>([]);
  const [profiles, setProfiles] = useState<AgentRoleProfile[]>([]);
  const [traffic, setTraffic] = useState<SwarmTrafficFeed | null>(null);
  const [discovering, setDiscovering] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [liveTrafficOpen, setLiveTrafficOpen] = useState(false);
  const [msgTarget, setMsgTarget] = useState("");
  const [msgBody, setMsgBody] = useState("");

  useEffect(() => {
    if (!selectedProjectId && activeProjectId) {
      setSelectedProjectId(activeProjectId);
    }
  }, [activeProjectId, selectedProjectId]);

  const discoverAll = useCallback(async () => {
    setDiscovering(true);
    try {
      await Promise.all([
        refreshAgents().catch(() => {}),
        perms.refreshSwarm().catch(() => {}),
      ]);
      if (isTauriRuntime()) {
        const [reg, prof, tr] = await Promise.all([
          alphaIpc.listProvidersRegistry().catch(() => []),
          alphaIpc.listAgentProfiles().catch(() => []),
          alphaIpc.getSwarmTraffic().catch(() => null),
        ]);
        setRegistryProviders(reg);
        setProfiles(prof);
        setTraffic(tr);
        void daemon.refreshCliStatus().catch(() => {});
        if (daemon.activeDaemonSessionId) {
          void daemon.refreshCatalog().catch(() => {});
        }
      }
    } finally {
      setDiscovering(false);
    }
  }, [refreshAgents, perms.refreshSwarm, daemon]);

  useEffect(() => {
    void discoverAll();
  }, []);

  // Build real unified model list from ALL existing backend sources (zero fabrication)
  const discoveredModels = useMemo<DiscoveredModel[]>(() => {
    const out: DiscoveredModel[] = [];
    const seen = new Set<string>();

    const pushUnique = (item: DiscoveredModel) => {
      if (!item.modelId) return;
      const dedup = `${item.providerId.toLowerCase()}::${item.modelId.toLowerCase()}`;
      if (seen.has(dedup)) return;
      seen.add(dedup);
      out.push(item);
    };

    // 1. Live `alpha serve` model catalog routes
    const routes = Array.isArray(daemon.modelCatalog?.available_model_routes)
      ? (daemon.modelCatalog?.available_model_routes as Record<string, unknown>[])
      : [];
    for (const r of routes) {
      const mid = String(r.model ?? r.id ?? "").trim();
      const pid = String(r.provider ?? "engine").trim();
      if (!mid) continue;
      pushUnique({
        key: `daemon:${pid}:${mid}`,
        providerId: pid,
        providerName: prettyProviderName(pid),
        modelId: mid,
        connected: r.available !== false,
        source: "daemon",
      });
    }

    // 2. Existing CLI Integrations (ChatGPT CLI, Antigravity CLI, Claude CLI, GitHub Copilot)
    for (const p of daemon.cliStatus?.providers ?? []) {
      const label = prettyProviderName(p.id);
      const mid = p.active_model || `${p.id}-default`;
      pushUnique({
        key: `cli:${p.id}:${mid}`,
        providerId: p.id,
        providerName: label,
        modelId: mid,
        connected: Boolean(p.authenticated),
        source: "cli",
        recommended: Boolean(p.authenticated) && out.every((x) => !x.recommended),
      });
    }

    // 3. Connected Swarm Agents (exact real discovery)
    for (const a of perms.swarmAgents) {
      pushUnique({
        key: `cli:${a.id}:default`,
        providerId: a.id,
        providerName: a.display_name,
        modelId: a.detail || `${a.display_name} CLI`,
        connected: Boolean(a.available),
        source: "cli",
      });
    }

    // 4. Provider Registry (OpenAI, Anthropic, Gemini, Ollama, OpenCode, Cline, Kilo, Kimi, Goose, custom...)
    for (const entry of registryProviders) {
      const modelId = entry.default_model || `${entry.name} (configured)`;
      pushUnique({
        key: `reg:${entry.id}:${modelId}`,
        providerId: entry.id,
        providerName: prettyProviderName(entry.name || entry.id),
        modelId,
        connected: Boolean(entry.configured || entry.local),
        source: "registry",
      });
    }

    // 5. Fallback from settings providers (still real config!)
    for (const p of settings?.providers ?? []) {
      const mid = p.selected_model || p.default_model || "";
      if (!mid) continue;
      pushUnique({
        key: `reg:${p.id}:${mid}`,
        providerId: p.id,
        providerName: prettyProviderName(p.id),
        modelId: mid,
        connected: Boolean(p.configured),
        source: "registry",
      });
    }

    // Mark first connected model as recommended when none marked yet
    if (!out.some((m) => m.recommended)) {
      const firstConn = out.find((m) => m.connected);
      if (firstConn) firstConn.recommended = true;
    }

    return out;
  }, [daemon.modelCatalog, daemon.cliStatus, perms.swarmAgents, registryProviders, settings?.providers]);

  useEffect(() => {
    if (!simpleModelKey && discoveredModels.length > 0) {
      const rec = discoveredModels.find((m) => m.recommended) || discoveredModels.find((m) => m.connected) || discoveredModels[0];
      if (rec) setSimpleModelKey(rec.key);
    }
  }, [discoveredModels, simpleModelKey]);

  const filteredGroupedModels = useMemo(() => {
    const q = modelSearch.trim().toLowerCase();
    const groups = new Map<string, { name: string; connected: boolean; items: DiscoveredModel[] }>();
    for (const m of discoveredModels) {
      if (connectedOnly && !m.connected) continue;
      if (
        q &&
        !m.modelId.toLowerCase().includes(q) &&
        !m.providerName.toLowerCase().includes(q) &&
        !m.providerId.toLowerCase().includes(q)
      ) {
        continue;
      }
      const existing = groups.get(m.providerName);
      if (existing) {
        existing.items.push(m);
        if (m.connected) existing.connected = true;
      } else {
        groups.set(m.providerName, {
          name: m.providerName,
          connected: m.connected,
          items: [m],
        });
      }
    }
    return Array.from(groups.values()).sort(
      (a, b) => Number(b.connected) - Number(a.connected) || a.name.localeCompare(b.name)
    );
  }, [discoveredModels, modelSearch, connectedOnly]);

  const selectedProject = useMemo(
    () => projects.find((p) => p.id === selectedProjectId) ?? null,
    [projects, selectedProjectId]
  );

  const selectedSimpleModel = useMemo(
    () => discoveredModels.find((m) => m.key === simpleModelKey) ?? null,
    [discoveredModels, simpleModelKey]
  );

  const connectedCount = useMemo(
    () => discoveredModels.filter((m) => m.connected).length,
    [discoveredModels]
  );

  const handleBrowseProject = async () => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Open the desktop app to browse folders." });
      return;
    }
    try {
      const selected = await openNativeDialog({ directory: true, multiple: false });
      if (typeof selected === "string" && selected.trim()) {
        const imported = await alphaIpc.importProject(selected);
        await refreshProjects();
        setSelectedProjectId(imported.id);
        setActiveProjectId(imported.id);
        pushToast({ tone: "success", title: `Selected ${imported.name}` });
      }
    } catch (err) {
      pushToast({ tone: "error", title: "Could not open folder", description: String(err) });
    }
  };

  const handleAttachContext = async () => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Attachments require the desktop app." });
      return;
    }
    try {
      const sel = await openNativeDialog({ multiple: true });
      const list = Array.isArray(sel) ? sel : typeof sel === "string" ? [sel] : [];
      if (list.length > 0) {
        setAttachments((prev) => Array.from(new Set([...prev, ...list])));
      }
    } catch (err) {
      pushToast({ tone: "error", title: "Attachment failed", description: String(err) });
    }
  };

  const toggleRole = (r: SwarmRole) => {
    setRoles((prev) =>
      prev.includes(r)
        ? prev.length > 1
          ? prev.filter((x) => x !== r)
          : prev
        : [...prev, r]
    );
  };

  const handleLaunchSwarm = async () => {
    const trimmed = taskPrompt.trim();
    if (!trimmed) {
      setStep(4);
      pushToast({ tone: "warning", title: "Describe what the swarm should accomplish first." });
      return;
    }
    if (!isTauriRuntime()) {
      pushToast({
        tone: "info",
        title: "Desktop backend required",
        description: "Launch inside the native ALPHA CODE desktop app to start real swarm runs.",
      });
      return;
    }

    setLaunching(true);
    try {
      if (selectedProjectId) setActiveProjectId(selectedProjectId);

      // Sync review configuration to real engine config when attached
      if (daemon.activeDaemonSessionId) {
        void daemon
          .patchConfig([
            { section: "features", key: "autoreview", value: autoreview ? "true" : "false" },
            { section: "features", key: "autojudge", value: autojudge ? "true" : "false" },
          ])
          .catch(() => {});
      }

      const contextNotes = [
        `Roles: ${roles.join(", ")} (target agents: ${agentCount}, assignment: ${assignmentMode})`,
        modelMode === "simple" && selectedSimpleModel
          ? `Model preference: ${selectedSimpleModel.providerName} / ${selectedSimpleModel.modelId}`
          : null,
        extraInstructions.trim() ? `Additional instructions:\n${extraInstructions.trim()}` : null,
        attachments.length > 0 ? `Attached:\n${attachments.map((p) => `- ${p}`).join("\n")}` : null,
      ]
        .filter(Boolean)
        .join("\n\n");

      const fullPrompt = contextNotes ? `${trimmed}\n\n${contextNotes}` : trimmed;
      const sid = daemon.activeDaemonSessionId || activeConversationId || "swarm-mission";

      await perms.startSwarmRun({
        sessionId: sid,
        workspaceId: selectedProjectId,
        workingDir: selectedProject?.path ?? null,
        prompt: fullPrompt,
        maxParallel,
      });

      pushToast({
        tone: "success",
        title: "Swarm launched",
        description: `Coordinating ${roles.length} role(s) on ${selectedProject?.name || "active workspace"}.`,
      });
      setView("live");
      void discoverAll();
    } catch (err) {
      pushToast({ tone: "error", title: "Could not launch swarm", description: String(err) });
    } finally {
      setLaunching(false);
    }
  };

  const handleControl = async (agentId: string, action: AgentControlAction) => {
    try {
      const res = await alphaIpc.controlAgent(agentId, action);
      pushToast({
        tone: res.ok ? "success" : "error",
        title: `${action}: ${agentId.slice(0, 12)}`,
        description: res.message,
      });
      await discoverAll();
    } catch (err) {
      pushToast({ tone: "error", title: `Action ${action} failed`, description: String(err) });
    }
  };

  const handleSendAgentMsg = async () => {
    if (!msgTarget || !msgBody.trim()) return;
    try {
      const res = await alphaIpc.sendAgentMessage(msgTarget, msgBody.trim(), "wake");
      pushToast({ tone: res.ok ? "success" : "error", title: res.message });
      if (res.ok) setMsgBody("");
      await discoverAll();
    } catch (err) {
      pushToast({ tone: "error", title: "Send failed", description: String(err) });
    }
  };

  const liveBadgeCount = perms.swarmRuns.length + (agents?.agents?.length ?? 0);

  return (
    <div className="swiss-canvas flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      {/* Compact Mission Header */}
      <div className="flex h-12 shrink-0 items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-5">
        <div className="flex items-center gap-3">
          <div className="flex items-center gap-2">
            <Users className="h-4 w-4 text-[var(--accent)]" strokeWidth={1.8} />
            <span className="text-[13px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]">
              Alpha Swarm
            </span>
          </div>

          <span aria-hidden="true" className="h-4 w-px bg-[var(--border-subtle)]" />

          <div className="flex items-center gap-1">
            {(
              [
                { id: "wizard", label: "New Mission" },
                { id: "live", label: liveBadgeCount > 0 ? `Live Swarm (${liveBadgeCount})` : "Live Swarm" },
              ] as const
            ).map((tab) => {
              const active = view === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setView(tab.id)}
                  className={cn(
                    "relative px-2.5 py-1 text-[12px] transition-colors cursor-pointer",
                    active
                      ? "font-semibold text-[var(--accent)]"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  )}
                >
                  {active && (
                    <motion.span
                      layoutId="swarm-view-underline"
                      transition={reducedMotion ? { duration: 0 } : { type: "spring", stiffness: 520, damping: 38 }}
                      className="absolute inset-x-1 -bottom-[9px] h-[2px] bg-[var(--accent)]"
                    />
                  )}
                  {tab.label}
                </button>
              );
            })}
          </div>
        </div>

        <button
          type="button"
          onClick={() => void discoverAll()}
          disabled={discovering}
          className="btn-tertiary btn-sm gap-1.5 text-[11.5px]"
        >
          <RefreshCw className={cn("h-3 w-3", discovering && "animate-spin")} />
          <span className="hidden sm:inline">Refresh</span>
        </button>
      </div>

      {/* Main Content */}
      {view === "wizard" ? (
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          {/* 5-Step Horizontal Progress System */}
          <div className="shrink-0 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-5 py-3">
            <div className="mx-auto flex max-w-[920px] items-center justify-between gap-2 overflow-x-auto">
              {STEPS.map((s, idx) => {
                const active = step === s.id;
                const done = step > s.id;
                return (
                  <div key={s.id} className="flex min-w-0 flex-1 items-center gap-2">
                    <button
                      type="button"
                      onClick={() => setStep(s.id)}
                      className={cn(
                        "flex shrink-0 items-center gap-2 text-left transition-colors cursor-pointer",
                        active
                          ? "text-[var(--accent)]"
                          : done
                            ? "text-[var(--text-primary)]"
                            : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      <span
                        className={cn(
                          "flex h-6 w-6 items-center justify-center border font-mono text-[10.5px] font-semibold transition-colors",
                          active
                            ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                            : done
                              ? "border-[var(--text-primary)] bg-[var(--text-primary)] text-[var(--inverse-text)]"
                              : "border-[var(--border-strong)] bg-[var(--bg-surface)]"
                        )}
                      >
                        {done ? <Check className="h-3 w-3" /> : s.num}
                      </span>
                      <span className="whitespace-nowrap text-[12px] font-medium">{s.label}</span>
                    </button>
                    {idx < STEPS.length - 1 && (
                      <div className="h-px min-w-[16px] flex-1 bg-[var(--border-subtle)]">
                        <div
                          className="h-full bg-[var(--accent)] transition-all duration-200"
                          style={{ width: done ? "100%" : "0%" }}
                        />
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          {/* Step Body */}
          <div className="min-h-0 flex-1 overflow-y-auto px-5 py-8 md:px-10">
            <div className="mx-auto max-w-[920px]">
              <AnimatePresence mode="wait" initial={false}>
                {/* STEP 01: Select Project */}
                {step === 1 && (
                  <motion.div
                    key="step-1"
                    initial={reducedMotion ? false : { opacity: 0, x: 10 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={reducedMotion ? undefined : { opacity: 0, x: -10 }}
                    transition={{ duration: 0.16, ease: QUICK_EASE }}
                    className="space-y-6"
                  >
                    <div className="flex flex-wrap items-end justify-between gap-4">
                      <div>
                        <div className="type-eyebrow mb-1.5">Step 01 of 05</div>
                        <h2 className="type-display">Select a project</h2>
                        <p className="mt-1 text-[13.5px] text-[var(--text-secondary)]">
                          Choose the repository or folder your swarm will work inside.
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => void handleBrowseProject()}
                        className="btn-secondary gap-1.5"
                      >
                        <FolderPlus className="h-3.5 w-3.5" />
                        Browse Folder
                      </button>
                    </div>

                    {projects.filter((p) => !p.archived).length === 0 ? (
                      <div className="border border-dashed border-[var(--border-strong)] bg-[var(--bg-surface)] px-6 py-14 text-center">
                        <FolderOpen className="mx-auto mb-3 h-7 w-7 text-[var(--text-secondary)]" strokeWidth={1.5} />
                        <div className="text-[14px] font-semibold text-[var(--text-primary)]">
                          No projects added yet
                        </div>
                        <p className="mx-auto mt-1 max-w-sm text-[12.5px] text-[var(--text-secondary)]">
                          {isTauriRuntime()
                            ? "Browse a local folder to give Alpha Swarm real workspace access."
                            : "Open the desktop app to select a local repository."}
                        </p>
                        <button
                          type="button"
                          onClick={() => void handleBrowseProject()}
                          className="btn-primary mt-4"
                        >
                          <FolderPlus className="h-3.5 w-3.5" />
                          Add Project Folder
                        </button>
                      </div>
                    ) : (
                      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                        {projects
                          .filter((p) => !p.archived)
                          .map((p) => {
                            const selected = selectedProjectId === p.id;
                            return (
                              <button
                                key={p.id}
                                type="button"
                                onClick={() => setSelectedProjectId(p.id)}
                                className={cn(
                                  "flex items-start justify-between gap-3 border p-4 text-left transition-colors cursor-pointer",
                                  selected
                                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                                )}
                              >
                                <div className="min-w-0">
                                  <div className="truncate text-[13.5px] font-semibold text-[var(--text-primary)]">
                                    {p.name}
                                  </div>
                                  <div className="mt-1 truncate font-mono text-[11px] text-[var(--text-secondary)]">
                                    {p.path}
                                  </div>
                                </div>
                                {selected && (
                                  <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent)]" />
                                )}
                              </button>
                            );
                          })}
                      </div>
                    )}
                  </motion.div>
                )}

                {/* STEP 02: Select Models */}
                {step === 2 && (
                  <motion.div
                    key="step-2"
                    initial={reducedMotion ? false : { opacity: 0, x: 10 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={reducedMotion ? undefined : { opacity: 0, x: -10 }}
                    transition={{ duration: 0.16, ease: QUICK_EASE }}
                    className="space-y-5"
                  >
                    <div className="flex flex-wrap items-end justify-between gap-4">
                      <div>
                        <div className="type-eyebrow mb-1.5">Step 02 of 05</div>
                        <h2 className="type-display">Select models</h2>
                        <p className="mt-1 text-[13.5px] text-[var(--text-secondary)]">
                          Live discovery across connected providers, CLIs, and local models ({connectedCount} ready).
                        </p>
                      </div>

                      <div className="flex border border-[var(--border-strong)] bg-[var(--bg-surface)]">
                        {(["simple", "advanced"] as const).map((m) => (
                          <button
                            key={m}
                            type="button"
                            onClick={() => setModelMode(m)}
                            className={cn(
                              "px-3 py-1.5 font-mono text-[11px] uppercase cursor-pointer transition-colors",
                              modelMode === m
                                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                            )}
                          >
                            {m}
                          </button>
                        ))}
                      </div>
                    </div>

                    {/* Search & filter */}
                    <div className="flex flex-wrap items-center gap-2">
                      <div className="swiss-input flex h-9 min-w-[220px] flex-1 items-center gap-2 bg-[var(--bg-surface)] px-3">
                        <Search className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                        <input
                          value={modelSearch}
                          onChange={(e) => setModelSearch(e.target.value)}
                          placeholder="Search Copilot, Antigravity, OpenCode, Cline, Kilo, Kimi, Goose, Ollama…"
                          className="w-full bg-transparent text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
                        />
                        {modelSearch && (
                          <button
                            type="button"
                            onClick={() => setModelSearch("")}
                            className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                          >
                            <X className="h-3.5 w-3.5" />
                          </button>
                        )}
                      </div>
                      <button
                        type="button"
                        onClick={() => setConnectedOnly((v) => !v)}
                        data-active={connectedOnly}
                        className="btn-secondary btn-sm"
                      >
                        {connectedOnly ? "Connected only" : "Show all"}
                      </button>
                    </div>

                    {modelMode === "advanced" && (
                      <div className="grid grid-cols-1 gap-2.5 border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 sm:grid-cols-2">
                        {ALL_ROLES.map((r) => (
                          <label key={r.id} className="space-y-1">
                            <span className="type-eyebrow">{r.label}</span>
                            <select
                              value={roleModelKeys[r.id] || simpleModelKey}
                              onChange={(e) =>
                                setRoleModelKeys((prev) => ({ ...prev, [r.id]: e.target.value }))
                              }
                              className="swiss-input h-9 w-full bg-[var(--bg-canvas)] px-2.5 font-mono text-[11.5px]"
                            >
                              {discoveredModels.length === 0 ? (
                                <option value="">No models discovered</option>
                              ) : (
                                discoveredModels.map((m) => (
                                  <option key={m.key} value={m.key}>
                                    {m.providerName} · {m.modelId}
                                    {m.connected ? "" : " (disconnected)"}
                                  </option>
                                ))
                              )}
                            </select>
                          </label>
                        ))}
                      </div>
                    )}

                    {/* Grouped live providers & models */}
                    {filteredGroupedModels.length === 0 ? (
                      <div className="border border-dashed border-[var(--border-strong)] bg-[var(--bg-surface)] px-6 py-12 text-center">
                        <div className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                          No live models discovered yet
                        </div>
                        <p className="mx-auto mt-1 max-w-md text-[12px] text-[var(--text-secondary)]">
                          {isTauriRuntime()
                            ? "Connect a provider or CLI integration in Settings to discover available models. Alpha Swarm never invents availability."
                            : "Open the native desktop app to query connected providers, CLIs, and local Ollama models."}
                        </p>
                      </div>
                    ) : (
                      <div className="space-y-4">
                        {filteredGroupedModels.map((group) => (
                          <div key={group.name} className="space-y-1.5">
                            <div className="flex items-center justify-between px-0.5">
                              <div className="flex items-center gap-2">
                                <span className="flex h-5 w-5 items-center justify-center border border-[var(--border-strong)] bg-[var(--bg-surface)] font-mono text-[9px] font-bold text-[var(--text-primary)]">
                                  {providerMonogram(group.name)}
                                </span>
                                <span className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                                  {group.name}
                                </span>
                              </div>
                              <span className="flex items-center gap-1.5 font-mono text-[10px] text-[var(--text-secondary)]">
                                <span
                                  className={cn(
                                    "h-1.5 w-1.5",
                                    group.connected ? "bg-[var(--success)]" : "bg-[var(--border-strong)]"
                                  )}
                                />
                                {group.connected ? "Connected" : "Disconnected"}
                              </span>
                            </div>

                            <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                              {group.items.slice(0, 8).map((m) => {
                                const selected = simpleModelKey === m.key;
                                return (
                                  <button
                                    key={m.key}
                                    type="button"
                                    onClick={() => setSimpleModelKey(m.key)}
                                    className={cn(
                                      "flex items-center justify-between gap-2 border px-3 py-2 text-left transition-colors cursor-pointer",
                                      selected
                                        ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                                    )}
                                  >
                                    <div className="min-w-0">
                                      <div className="flex items-center gap-1.5">
                                        <span className="truncate font-mono text-[11.5px] font-medium text-[var(--text-primary)]">
                                          {m.modelId}
                                        </span>
                                        {m.recommended && (
                                          <span className="border border-[var(--accent-border)] px-1 font-mono text-[8.5px] uppercase text-[var(--accent)]">
                                            Rec
                                          </span>
                                        )}
                                      </div>
                                    </div>
                                    {selected && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />}
                                  </button>
                                );
                              })}
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </motion.div>
                )}

                {/* STEP 03: Configure Swarm */}
                {step === 3 && (
                  <motion.div
                    key="step-3"
                    initial={reducedMotion ? false : { opacity: 0, x: 10 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={reducedMotion ? undefined : { opacity: 0, x: -10 }}
                    transition={{ duration: 0.16, ease: QUICK_EASE }}
                    className="space-y-6"
                  >
                    <div>
                      <div className="type-eyebrow mb-1.5">Step 03 of 05</div>
                      <h2 className="type-display">Configure your swarm</h2>
                      <p className="mt-1 text-[13.5px] text-[var(--text-secondary)]">
                        Simple mission controls. Advanced settings stay tucked away until needed.
                      </p>
                    </div>

                    <div className="grid grid-cols-1 gap-6 sm:grid-cols-2">
                      <div className="space-y-2">
                        <div className="type-eyebrow">Number of agents</div>
                        <div className="grid grid-cols-4 gap-2">
                          {[2, 3, 4, 6].map((n) => (
                            <button
                              key={n}
                              type="button"
                              onClick={() => setAgentCount(n)}
                              className={cn(
                                "h-11 border font-mono text-[14px] font-semibold transition-colors cursor-pointer",
                                agentCount === n
                                  ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                                  : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
                              )}
                            >
                              {n}
                            </button>
                          ))}
                        </div>
                      </div>

                      <div className="space-y-2">
                        <div className="type-eyebrow">Assignment mode</div>
                        <div className="grid grid-cols-2 gap-2">
                          {(
                            [
                              { id: "auto", label: "Automatic" },
                              { id: "manual", label: "Manual" },
                            ] as const
                          ).map((opt) => (
                            <button
                              key={opt.id}
                              type="button"
                              onClick={() => setAssignmentMode(opt.id)}
                              className={cn(
                                "h-11 border text-[13px] font-medium transition-colors cursor-pointer",
                                assignmentMode === opt.id
                                  ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
                                  : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
                              )}
                            >
                              {opt.label}
                            </button>
                          ))}
                        </div>
                      </div>
                    </div>

                    <div className="space-y-2">
                      <div className="type-eyebrow">Agent roles</div>
                      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                        {ALL_ROLES.map((r) => {
                          const active = roles.includes(r.id);
                          return (
                            <button
                              key={r.id}
                              type="button"
                              onClick={() => toggleRole(r.id)}
                              className={cn(
                                "flex items-start justify-between gap-3 border p-3.5 text-left transition-colors cursor-pointer",
                                active
                                  ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                                  : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                              )}
                            >
                              <div>
                                <div className="text-[13px] font-semibold text-[var(--text-primary)]">
                                  {r.label}
                                </div>
                                <div className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                                  {r.desc}
                                </div>
                              </div>
                              <span
                                className={cn(
                                  "mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center border",
                                  active
                                    ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                                    : "border-[var(--border-strong)]"
                                )}
                              >
                                {active && <Check className="h-3 w-3" />}
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                      {[
                        {
                          label: "Autoreview",
                          desc: "Automatically review diffs before finalizing.",
                          checked: autoreview,
                          toggle: () => setAutoreview((v) => !v),
                        },
                        {
                          label: "Autojudge",
                          desc: "Score agent outputs with quality gates.",
                          checked: autojudge,
                          toggle: () => setAutojudge((v) => !v),
                        },
                      ].map((gate) => (
                        <button
                          key={gate.label}
                          type="button"
                          onClick={gate.toggle}
                          className={cn(
                            "flex items-center justify-between gap-3 border p-3.5 text-left transition-colors cursor-pointer",
                            gate.checked
                              ? "border-[var(--accent)] bg-[var(--bg-surface)]"
                              : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
                          )}
                        >
                          <div>
                            <div className="text-[13px] font-semibold text-[var(--text-primary)]">
                              {gate.label}
                            </div>
                            <div className="text-[11.5px] text-[var(--text-secondary)]">{gate.desc}</div>
                          </div>
                          <span
                            className={cn(
                              "font-mono text-[10px] font-semibold uppercase px-2 py-0.5 border",
                              gate.checked
                                ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                                : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                            )}
                          >
                            {gate.checked ? "On" : "Off"}
                          </span>
                        </button>
                      ))}
                    </div>

                    {/* Expandable Advanced Settings */}
                    <div className="border-t border-[var(--border-subtle)] pt-3">
                      <button
                        type="button"
                        onClick={() => setAdvancedOpen((v) => !v)}
                        className="flex items-center gap-1.5 font-mono text-[11px] uppercase tracking-[0.06em] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        {advancedOpen ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
                        Advanced settings
                      </button>
                      {advancedOpen && (
                        <div className="mt-3 grid grid-cols-1 gap-3 border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 sm:grid-cols-2">
                          <label className="space-y-1">
                            <span className="type-eyebrow">Max parallel tasks</span>
                            <select
                              value={maxParallel}
                              onChange={(e) => setMaxParallel(Number(e.target.value))}
                              className="swiss-input h-9 w-full bg-[var(--bg-canvas)] px-2.5 font-mono text-[12px]"
                            >
                              {[1, 2, 3, 4].map((v) => (
                                <option key={v} value={v}>
                                  {v} concurrent task{v === 1 ? "" : "s"}
                                </option>
                              ))}
                            </select>
                          </label>
                          <div className="space-y-1">
                            <span className="type-eyebrow">Saved profiles</span>
                            <div className="text-[12px] text-[var(--text-secondary)] pt-2">
                              {profiles.length > 0
                                ? `${profiles.length} profile(s) available`
                                : "Using built-in role defaults"}
                            </div>
                          </div>
                        </div>
                      )}
                    </div>
                  </motion.div>
                )}

                {/* STEP 04: Describe Your Task */}
                {step === 4 && (
                  <motion.div
                    key="step-4"
                    initial={reducedMotion ? false : { opacity: 0, x: 10 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={reducedMotion ? undefined : { opacity: 0, x: -10 }}
                    transition={{ duration: 0.16, ease: QUICK_EASE }}
                    className="space-y-5"
                  >
                    <div>
                      <div className="type-eyebrow mb-1.5">Step 04 of 05</div>
                      <h2 className="type-display">Describe your task</h2>
                      <p className="mt-1 text-[13.5px] text-[var(--text-secondary)]">
                        Give the swarm a clear objective. Alpha Swarm handles task decomposition and coordination.
                      </p>
                    </div>

                    <div className="border border-[var(--border-strong)] bg-[var(--bg-surface)]">
                      <textarea
                        rows={7}
                        value={taskPrompt}
                        onChange={(e) => setTaskPrompt(e.target.value)}
                        placeholder="What do you want your swarm to accomplish?"
                        className="w-full resize-none bg-transparent p-4 text-[14.5px] leading-[1.6] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
                      />
                      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] px-3 py-2">
                        <div className="flex flex-wrap items-center gap-2">
                          <button
                            type="button"
                            onClick={() => void handleAttachContext()}
                            className="btn-tertiary btn-sm gap-1.5"
                          >
                            <Paperclip className="h-3.5 w-3.5" /> Attach context
                          </button>
                          {attachments.map((p) => (
                            <span
                              key={p}
                              className="inline-flex items-center gap-1 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-0.5 font-mono text-[10.5px]"
                            >
                              <FileCode2 className="h-3 w-3 text-[var(--accent)]" />
                              <span className="max-w-[140px] truncate">{p.split(/[/\\]/).pop()}</span>
                              <button
                                type="button"
                                onClick={() => setAttachments((prev) => prev.filter((x) => x !== p))}
                                className="hover:text-[var(--error)] cursor-pointer"
                              >
                                <X className="h-3 w-3" />
                              </button>
                            </span>
                          ))}
                        </div>
                        <button
                          type="button"
                          onClick={() => setExtraOpen((v) => !v)}
                          className="font-mono text-[10.5px] text-[var(--text-secondary)] hover:text-[var(--accent)] cursor-pointer"
                        >
                          {extraOpen ? "Hide extra instructions" : "+ Extra instructions"}
                        </button>
                      </div>
                      {extraOpen && (
                        <div className="border-t border-[var(--border-subtle)] p-3">
                          <textarea
                            rows={3}
                            value={extraInstructions}
                            onChange={(e) => setExtraInstructions(e.target.value)}
                            placeholder="Optional constraints, coding conventions, or verification commands…"
                            className="w-full resize-none bg-transparent text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
                          />
                        </div>
                      )}
                    </div>

                    {/* Concise summary strip */}
                    <div className="flex flex-wrap items-center gap-4 border-t border-[var(--border-subtle)] pt-3 font-mono text-[11px] text-[var(--text-secondary)]">
                      <span>
                        PROJECT: <strong className="text-[var(--text-primary)]">{selectedProject?.name || "Active workspace"}</strong>
                      </span>
                      <span>
                        MODEL: <strong className="text-[var(--text-primary)]">{selectedSimpleModel?.modelId || "Auto"}</strong>
                      </span>
                      <span>
                        AGENTS: <strong className="text-[var(--text-primary)]">{agentCount} ({roles.join(", ")})</strong>
                      </span>
                    </div>
                  </motion.div>
                )}

                {/* STEP 05: Review & Launch */}
                {step === 5 && (
                  <motion.div
                    key="step-5"
                    initial={reducedMotion ? false : { opacity: 0, x: 10 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={reducedMotion ? undefined : { opacity: 0, x: -10 }}
                    transition={{ duration: 0.16, ease: QUICK_EASE }}
                    className="space-y-6"
                  >
                    <div>
                      <div className="type-eyebrow mb-1.5">Step 05 of 05</div>
                      <h2 className="type-display">Review & launch</h2>
                      <p className="mt-1 text-[13.5px] text-[var(--text-secondary)]">
                        Confirm your mission brief before Alpha Swarm begins coordinated execution.
                      </p>
                    </div>

                    <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                      {[
                        { label: "Project", value: selectedProject ? `${selectedProject.name} — ${selectedProject.path}` : "Current workspace" },
                        {
                          label: "Models & Providers",
                          value:
                            modelMode === "simple"
                              ? selectedSimpleModel
                                ? `${selectedSimpleModel.providerName} · ${selectedSimpleModel.modelId}`
                                : "Auto-selected from connected CLI agents"
                              : roles.map((r) => `${r}: ${discoveredModels.find((m) => m.key === (roleModelKeys[r] || simpleModelKey))?.modelId || "auto"}`).join(" · "),
                        },
                        { label: "Agent Count", value: `${agentCount} (${assignmentMode} assignment, max ${maxParallel} parallel)` },
                        { label: "Roles", value: roles.map((r) => r[0].toUpperCase() + r.slice(1)).join(", ") },
                        { label: "Quality Gates", value: `Autoreview: ${autoreview ? "On" : "Off"} · Autojudge: ${autojudge ? "On" : "Off"}` },
                        { label: "Task", value: taskPrompt.trim() || "(No task entered yet)" },
                      ].map((row) => (
                        <div key={row.label} className="grid grid-cols-1 gap-1 px-4 py-3 sm:grid-cols-12 sm:gap-4">
                          <div className="type-eyebrow sm:col-span-3">{row.label}</div>
                          <div className="text-[13px] text-[var(--text-primary)] sm:col-span-9 whitespace-pre-wrap break-words">
                            {row.value}
                          </div>
                        </div>
                      ))}
                    </div>

                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <button
                        type="button"
                        onClick={() => setStep(4)}
                        className="btn-secondary gap-1.5"
                      >
                        <ArrowLeft className="h-3.5 w-3.5" /> Edit Task
                      </button>
                      <button
                        type="button"
                        disabled={launching || !taskPrompt.trim()}
                        onClick={() => void handleLaunchSwarm()}
                        className="btn-primary h-10 px-6 text-[13.5px] gap-2"
                      >
                        {launching ? (
                          <Loader2 className="h-4 w-4 animate-spin" />
                        ) : (
                          <Play className="h-3.5 w-3.5 fill-current" />
                        )}
                        Launch Swarm
                      </button>
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </div>

          {/* Clean Footer Navigation */}
          <div className="flex h-14 shrink-0 items-center justify-between border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] px-5">
            <button
              type="button"
              disabled={step === 1}
              onClick={() => setStep((prev) => Math.max(1, prev - 1) as WizardStep)}
              className="btn-secondary btn-sm gap-1.5"
            >
              <ArrowLeft className="h-3.5 w-3.5" /> Back
            </button>

            <span className="font-mono text-[11px] text-[var(--text-secondary)]">
              Step {step} / 5
            </span>

            {step < 5 ? (
              <button
                type="button"
                disabled={step === 4 && !taskPrompt.trim()}
                onClick={() => setStep((prev) => Math.min(5, prev + 1) as WizardStep)}
                className="btn-primary btn-sm gap-1.5"
              >
                Continue <ArrowRight className="h-3.5 w-3.5" />
              </button>
            ) : (
              <button
                type="button"
                disabled={launching || !taskPrompt.trim()}
                onClick={() => void handleLaunchSwarm()}
                className="btn-primary btn-sm gap-1.5"
              >
                <Play className="h-3 w-3 fill-current" /> Launch
              </button>
            )}
          </div>
        </div>
      ) : (
        /* LIVE SWARM WORKSPACE (Strictly separated from configuration) */
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-6 md:px-10">
          <div className="mx-auto max-w-[920px] space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="type-display">Live Swarm</h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  Real agent activity, task progress, and inter-agent communication.
                </p>
              </div>
              <button
                type="button"
                onClick={() => {
                  setStep(1);
                  setView("wizard");
                }}
                className="btn-primary btn-sm gap-1.5"
              >
                <Plus className="h-3.5 w-3.5" /> New Mission
              </button>
            </div>

            {/* Active / Recent Orchestrator Runs */}
            {perms.swarmRuns.length > 0 && (
              <div className="space-y-3">
                <div className="type-eyebrow">Orchestrator Runs ({perms.swarmRuns.length})</div>
                {perms.swarmRuns.map((run) => (
                  <CompactSwarmInspector
                    key={run.run_id}
                    run={run}
                    onCancel={(id) => void perms.cancelSwarmRun(id)}
                    onOpenAccess={() => {}}
                  />
                ))}
              </div>
            )}

            {/* Connected Daemon Agents */}
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <span className="type-eyebrow">
                  Active Agents ({agents?.agents?.length ?? 0})
                </span>
                {agents?.daemon_error && (
                  <span className="inline-flex items-center gap-1 font-mono text-[10.5px] text-[var(--warning)]">
                    <AlertTriangle className="h-3 w-3" /> {agents.daemon_error}
                  </span>
                )}
              </div>

              {(agents?.agents?.length ?? 0) === 0 ? (
                perms.swarmRuns.length === 0 ? (
                  <div className="border border-dashed border-[var(--border-strong)] bg-[var(--bg-surface)] px-6 py-12 text-center">
                    <Bot className="mx-auto mb-2.5 h-6 w-6 text-[var(--text-secondary)]" strokeWidth={1.5} />
                    <div className="text-[13.5px] font-semibold text-[var(--text-primary)]">
                      No active swarm running
                    </div>
                    <p className="mt-1 text-[12px] text-[var(--text-secondary)]">
                      Launch a mission from the 5-step wizard to see live agent coordination here.
                    </p>
                    <button
                      type="button"
                      onClick={() => setView("wizard")}
                      className="btn-secondary btn-sm mt-4"
                    >
                      Start New Mission
                    </button>
                  </div>
                ) : null
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                  {agents?.agents.map((a) => (
                    <div key={a.id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="h-2 w-2 bg-[var(--accent)]" />
                          <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                            {a.label || a.id.slice(0, 12)}
                          </span>
                          <span className="font-mono text-[10px] uppercase text-[var(--text-secondary)]">
                            {a.status}
                          </span>
                        </div>
                        {a.assigned_task && (
                          <div className="mt-0.5 truncate pl-4 text-[12px] text-[var(--text-secondary)]">
                            {a.assigned_task}
                          </div>
                        )}
                      </div>
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => void handleControl(a.id, "retry")}
                          className="btn-tertiary btn-sm"
                          title="Retry"
                        >
                          <RotateCcw className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleControl(a.id, "stop")}
                          className="btn-tertiary btn-sm text-[var(--error)]"
                          title="Stop agent"
                        >
                          <Square className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {/* Expandable Inter-Agent Communication */}
            <div className="border-t border-[var(--border-subtle)] pt-3">
              <button
                type="button"
                onClick={() => setLiveTrafficOpen((v) => !v)}
                className="flex items-center gap-1.5 font-mono text-[11px] uppercase tracking-[0.06em] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                {liveTrafficOpen ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
                Inter-agent communication ({traffic?.combined_edges?.length ?? 0})
              </button>
              {liveTrafficOpen && (
                <div className="mt-3 space-y-3 border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                  {(traffic?.combined_edges?.length ?? 0) === 0 ? (
                    <div className="text-[12px] text-[var(--text-secondary)]">
                      No inter-agent messages recorded yet.
                    </div>
                  ) : (
                    <div className="max-h-56 space-y-1.5 overflow-y-auto font-mono text-[11px]">
                      {traffic?.combined_edges.slice(0, 40).map((e, idx) => (
                        <div key={idx} className="border-b border-[var(--border-subtle)] pb-1.5">
                          <span className="text-[var(--accent)]">{e.from}</span> →{" "}
                          <span className="text-[var(--text-primary)]">{e.to}</span>
                          {e.summary && (
                            <div className="text-[var(--text-secondary)]">{e.summary}</div>
                          )}
                        </div>
                      ))}
                    </div>
                  )}

                  {(agents?.agents?.length ?? 0) > 0 && (
                    <div className="flex flex-wrap gap-2 border-t border-[var(--border-subtle)] pt-2.5">
                      <select
                        value={msgTarget}
                        onChange={(e) => setMsgTarget(e.target.value)}
                        className="swiss-input h-8 px-2 font-mono text-[11px]"
                      >
                        <option value="">Target agent…</option>
                        {agents?.agents.map((a) => (
                          <option key={a.id} value={a.id}>
                            {a.label || a.id.slice(0, 12)}
                          </option>
                        ))}
                      </select>
                      <input
                        value={msgBody}
                        onChange={(e) => setMsgBody(e.target.value)}
                        placeholder="Send message…"
                        className="swiss-input h-8 flex-1 px-2.5 text-[12px]"
                      />
                      <button
                        type="button"
                        onClick={() => void handleSendAgentMsg()}
                        className="btn-secondary btn-sm gap-1"
                      >
                        <Send className="h-3 w-3" /> Send
                      </button>
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
