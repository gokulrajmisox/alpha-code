import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { alphaIpc, isTauriRuntime } from "./ipc";
import type {
  AlphaConfigSnapshot,
  CliIntegrationsSnapshot,
  ConfigPatchEntry,
  DaemonChatItem,
  DaemonSessionEvent,
  DaemonSessionSnapshot,
  DaemonToolCard,
  DiscoveredSkill,
  InspectorTab,
  ResponseLifecycleState,
  SharedSessionSummary,
  SlashCommandDef,
  SlashCommandOutcome,
} from "./types";

interface DaemonStoreValue {
  daemonReady: boolean;
  attaching: boolean;
  sharedSessions: SharedSessionSummary[];
  activeDaemonSessionId: string | null;
  snapshot: DaemonSessionSnapshot | null;
  messages: DaemonChatItem[];
  modelCatalog: Record<string, unknown> | null;
  tools: Record<string, unknown>[];
  disabledTools: string[];
  slashCommands: SlashCommandDef[];
  skills: DiscoveredSkill[];
  alphaConfig: AlphaConfigSnapshot | null;
  accountUsage: Record<string, unknown> | null;
  cliStatus: CliIntegrationsSnapshot | null;
  pendingStdin: { request_id: string; prompt?: string } | null;
  queuedFollowUps: Record<string, unknown>[];
  canUndoRewind: boolean;
  responseState: ResponseLifecycleState;
  inspectorOpen: boolean;
  setInspectorOpen: (open: boolean) => void;
  inspectorTab: InspectorTab;
  setInspectorTab: (tab: InspectorTab) => void;
  openInspectorTab: (tab: InspectorTab) => void;
  lastError: string | null;
  refreshSharedSessions: () => Promise<SharedSessionSummary[]>;
  attachSession: (opts?: {
    workingDir?: string | null;
    targetSessionId?: string | null;
    autoStart?: boolean;
  }) => Promise<string | null>;
  detachActiveSession: () => Promise<void>;
  sendDaemonMessage: (opts: {
    content: string;
    images?: [string, string][];
    activeSkill?: string | null;
    workingDir?: string | null;
  }) => Promise<boolean>;
  softInterrupt: (content: string, images?: [string, string][], urgent?: boolean) => Promise<boolean>;
  cancelSoftInterrupts: (clientIds?: string[]) => Promise<void>;
  cancelGeneration: () => Promise<void>;
  backgroundRunningTool: () => Promise<void>;
  submitStdin: (input: string) => Promise<void>;
  runSlash: (rawInput: string, projectId?: string | null) => Promise<SlashCommandOutcome | null>;
  setModel: (model: string) => Promise<{ ok: boolean; model?: string; provider?: string; error?: string }>;
  setRoute: (route: {
    model: string;
    providerLabel: string;
    apiMethod: string;
    detail?: string | null;
  }) => Promise<{ ok: boolean; model?: string; provider?: string; error?: string }>;
  refreshCliStatus: () => Promise<CliIntegrationsSnapshot | null>;
  connectProviderCli: (
    providerId: "openai" | "antigravity" | "claude" | "copilot" | "kilo" | "kimi" | "kiro",
    workingDir?: string | null
  ) => Promise<{ ok: boolean; message: string }>;
  setEffort: (effort: string) => Promise<void>;
  setServiceTier: (tier: string) => Promise<void>;
  setContextCap: (cap: number | null) => Promise<void>;
  setCompactionMode: (mode: string) => Promise<void>;
  refreshCatalog: () => Promise<void>;
  refreshUsage: () => Promise<void>;
  refreshTools: () => Promise<void>;
  toggleTool: (name: string, enabled: boolean) => Promise<void>;
  refreshConfig: () => Promise<void>;
  patchConfig: (patches: ConfigPatchEntry[]) => Promise<AlphaConfigSnapshot | null>;
  refreshSkillsAndCommands: (projectId?: string | null) => Promise<void>;
  forkActive: () => Promise<string | null>;
  transferActive: () => Promise<string | null>;
  compactActive: () => Promise<void>;
  rewindTo: (messageIndex: number) => Promise<void>;
  undoRewind: () => Promise<void>;
  renameActive: (title: string | null) => Promise<void>;
  bookmarkActive: (saved: boolean, label?: string | null) => Promise<void>;
  clearActive: () => Promise<void>;
  refreshHistory: () => Promise<void>;
  appendCard: (item: DaemonChatItem) => void;
  setActiveDaemonSessionId: (id: string | null) => void;
}

const DaemonStoreContext = createContext<DaemonStoreValue | null>(null);

function lastTurnHasAssistantText(items: DaemonChatItem[]): boolean {
  for (let i = items.length - 1; i >= 0; i -= 1) {
    const it = items[i];
    if (it.role === "user") return false;
    if (it.role === "assistant" && it.content.trim().length > 0) return true;
  }
  return false;
}

function normalizeHistoryMessages(history: Record<string, unknown>): DaemonChatItem[] {
  const raw = Array.isArray(history?.messages) ? history.messages : [];
  const items: DaemonChatItem[] = [];
  raw.forEach((m, idx) => {
    if (!m || typeof m !== "object") return;
    const rec = m as Record<string, unknown>;
    const roleRaw = String(rec.role ?? "assistant").toLowerCase();
    const role: DaemonChatItem["role"] =
      roleRaw === "user" ? "user" : roleRaw === "system" ? "system" : "assistant";
    let content = "";
    const tools: DaemonToolCard[] = [];
    if (typeof rec.content === "string") {
      content = rec.content;
    } else if (rec.content && typeof rec.content === "object" && !Array.isArray(rec.content)) {
      const cObj = rec.content as Record<string, unknown>;
      if (typeof cObj.text === "string") content = cObj.text;
      else if (typeof cObj.output_text === "string") content = cObj.output_text;
    } else if (Array.isArray(rec.content)) {
      const parts: string[] = [];
      for (const block of rec.content) {
        if (typeof block === "string") {
          parts.push(block);
          continue;
        }
        if (!block || typeof block !== "object") continue;
        const b = block as Record<string, unknown>;
        const bt = String(b.type ?? "");
        if ((bt === "text" || bt === "output_text" || !bt) && typeof b.text === "string") parts.push(b.text);
        else if (bt === "tool_use" || bt === "tool_call") {
          tools.push({
            id: String(b.id ?? `hist-tool-${idx}-${tools.length}`),
            name: String(b.name ?? "tool"),
            input: typeof b.input === "string" ? b.input : JSON.stringify(b.input ?? {}, null, 2),
            output: "",
            status: "done",
          });
        } else if (bt === "tool_result") {
          const cid = String(b.tool_use_id ?? b.call_id ?? "");
          const outText =
            typeof b.content === "string" ? b.content : JSON.stringify(b.content ?? "");
          const existing = tools.find((t) => t.id === cid);
          if (existing) {
            existing.output = outText;
            existing.status = b.is_error ? "error" : "done";
          }
        }
      }
      content = parts.join("\n");
    }
    if (!content) {
      if (typeof rec.text === "string") content = rec.text;
      else if (typeof rec.output === "string") content = rec.output;
    }
    if (!content && tools.length === 0) return;
    items.push({
      id: String(rec.id ?? `hist-${idx}`),
      role,
      content,
      turnId: typeof rec.turn_id === "number" ? rec.turn_id : null,
      tools: tools.length > 0 ? tools : undefined,
      reasoning: typeof rec.reasoning === "string" ? rec.reasoning : undefined,
      reasoningDone: true,
      timestamp: typeof rec.timestamp === "string" ? rec.timestamp : undefined,
      source: "daemon",
    });
  });
  return items;
}

export function DaemonStoreProvider({ children }: { children: React.ReactNode }) {
  const [daemonReady, setDaemonReady] = useState(false);
  const [attaching, setAttaching] = useState(false);
  const [sharedSessions, setSharedSessions] = useState<SharedSessionSummary[]>([]);
  const [activeDaemonSessionId, setActiveDaemonSessionId] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<DaemonSessionSnapshot | null>(null);
  const [messages, setMessages] = useState<DaemonChatItem[]>([]);
  const [modelCatalog, setModelCatalog] = useState<Record<string, unknown> | null>(null);
  const [tools, setTools] = useState<Record<string, unknown>[]>([]);
  const [disabledTools, setDisabledTools] = useState<string[]>([]);
  const [slashCommands, setSlashCommands] = useState<SlashCommandDef[]>([]);
  const [skills, setSkills] = useState<DiscoveredSkill[]>([]);
  const [alphaConfig, setAlphaConfig] = useState<AlphaConfigSnapshot | null>(null);
  const [accountUsage, setAccountUsage] = useState<Record<string, unknown> | null>(null);
  const [cliStatus, setCliStatus] = useState<CliIntegrationsSnapshot | null>(null);
  const [pendingStdin, setPendingStdin] = useState<{ request_id: string; prompt?: string } | null>(null);
  const autoBootAttemptedRef = useRef(false);
  const [queuedFollowUps, setQueuedFollowUps] = useState<Record<string, unknown>[]>([]);
  const [canUndoRewind, setCanUndoRewind] = useState(false);
  const [responseState, setResponseState] = useState<ResponseLifecycleState>("idle");
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>("todos");
  const [lastError, setLastError] = useState<string | null>(null);

  const activeSidRef = useRef<string | null>(null);
  const refreshHistoryRef = useRef<() => Promise<void>>(async () => {});
  const messagesRef = useRef<DaemonChatItem[]>([]);
  // Per-session background buffer so switching conversations during Antigravity / daemon
  // execution NEVER drops streamed assistant deltas, tool activity, errors, or completion.
  const bgBufferRef = useRef<Record<string, DaemonChatItem[]>>({});
  const bgStateRef = useRef<Record<string, ResponseLifecycleState>>({});
  const finalizeTimersRef = useRef<number[]>([]);
  useEffect(() => {
    return () => {
      for (const id of finalizeTimersRef.current) window.clearTimeout(id);
      finalizeTimersRef.current = [];
    };
  }, []);
  useEffect(() => {
    activeSidRef.current = activeDaemonSessionId;
  }, [activeDaemonSessionId]);
  useEffect(() => {
    messagesRef.current = messages;
    if (activeSidRef.current) {
      bgBufferRef.current[activeSidRef.current] = messages;
    }
  }, [messages]);

  const setActiveDaemonSessionIdSync = useCallback((id: string | null) => {
    activeSidRef.current = id;
    setActiveDaemonSessionId(id);
  }, []);

  const appendCard = useCallback((item: DaemonChatItem) => {
    setMessages((prev) => [...prev, item]);
  }, []);

  const openInspectorTab = useCallback((tab: InspectorTab) => {
    setInspectorTab(tab);
    setInspectorOpen(true);
  }, []);

  const refreshSharedSessions = useCallback(async (): Promise<SharedSessionSummary[]> => {
    if (!isTauriRuntime()) return [];
    try {
      const list = await alphaIpc.daemonListSessions(true, 100);
      setSharedSessions(list);
      return list;
    } catch {
      return [];
    }
  }, []);

  const refreshConfig = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const cfg = await alphaIpc.getAlphaConfig();
      setAlphaConfig(cfg);
    } catch {
      // ignore
    }
  }, []);

  const refreshSkillsAndCommands = useCallback(async (projectId?: string | null) => {
    if (!isTauriRuntime()) return;
    try {
      const [sk, cmds] = await Promise.all([
        alphaIpc.listSkills(projectId),
        alphaIpc.listSlashCommands(projectId),
      ]);
      setSkills(sk);
      setSlashCommands(cmds);
    } catch {
      // ignore
    }
  }, []);

  const refreshHistory = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid || !isTauriRuntime()) return;
    try {
      const h = await alphaIpc.daemonGetHistory(sid);
      setMessages(normalizeHistoryMessages(h));
    } catch (e) {
      setLastError(String(e));
    }
  }, []);
  useEffect(() => {
    refreshHistoryRef.current = refreshHistory;
  }, [refreshHistory]);

  const refreshCatalog = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid || !isTauriRuntime()) return;
    try {
      const cat = await alphaIpc.daemonGetModelCatalog(sid, true);
      setModelCatalog(cat);
    } catch {
      // ignore
    }
  }, []);

  const refreshTools = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid || !isTauriRuntime()) return;
    try {
      const list = await alphaIpc.daemonListTools(sid);
      setTools(list);
    } catch {
      // ignore
    }
  }, []);

  const refreshUsage = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid || !isTauriRuntime()) return;
    try {
      const u = await alphaIpc.daemonAccountUsage(sid);
      setAccountUsage(u);
    } catch {
      // ignore
    }
  }, []);

  const refreshCliStatus = useCallback(async () => {
    if (!isTauriRuntime()) return null;
    try {
      const snap = await alphaIpc.getCliIntegrationsStatus(activeSidRef.current);
      setCliStatus(snap);
      return snap;
    } catch {
      return null;
    }
  }, []);

  // Initial load of shared sessions, config.toml, skills, slash commands, and CLI status.
  useEffect(() => {
    if (!isTauriRuntime()) return;
    void refreshSharedSessions();
    void refreshConfig();
    void refreshSkillsAndCommands(null);
    void refreshCliStatus();
  }, [refreshSharedSessions, refreshConfig, refreshSkillsAndCommands, refreshCliStatus]);

  // Subscribe once to real-time `alpha://daemon-session-event` stream.
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    void listen<DaemonSessionEvent>("alpha://daemon-session-event", (event) => {
      const ev = event.payload;
      if (!ev) return;
      const p = ev.payload ?? {};

      // Buffer background conversation events instead of dropping them on conversation switch.
      if (ev.session_id !== activeSidRef.current) {
        const buf = bgBufferRef.current[ev.session_id] ?? [];
        if (ev.event_type === "turn_started") {
          bgStateRef.current[ev.session_id] = "starting";
        } else if (ev.event_type === "text_delta" || ev.event_type === "text_replace") {
          const delta = String(p.text ?? "");
          if (delta) {
            bgStateRef.current[ev.session_id] = "streaming";
            const last = buf[buf.length - 1];
            const sameTurn =
              last &&
              last.role === "assistant" &&
              last.source === "daemon" &&
              (ev.turn_id == null || last.turnId == null || last.turnId === ev.turn_id);
            if (sameTurn) {
              const merged =
                ev.event_type === "text_replace"
                  ? delta
                  : last.content === delta
                    ? last.content
                    : last.content + delta;
              bgBufferRef.current[ev.session_id] = [
                ...buf.slice(0, -1),
                { ...last, turnId: ev.turn_id ?? last.turnId, content: merged },
              ];
            } else {
              bgBufferRef.current[ev.session_id] = [
                ...buf,
                {
                  id: `stream-${ev.session_id}-${ev.turn_id ?? Date.now()}`,
                  role: "assistant",
                  turnId: ev.turn_id ?? null,
                  content: delta,
                  source: "daemon",
                  timestamp: new Date().toISOString(),
                },
              ];
            }
          }
        } else if (ev.event_type === "tool_start" || ev.event_type === "tool_exec" || ev.event_type === "tool_done") {
          bgStateRef.current[ev.session_id] = "executing_tools";
          const toolId = String(p.id ?? p.call_id ?? "");
          const toolName = String(p.name ?? "tool");
          const copy = [...buf];
          let idx = copy.length - 1;
          if (
            idx < 0 ||
            copy[idx].role !== "assistant" ||
            copy[idx].source !== "daemon" ||
            (ev.turn_id != null && copy[idx].turnId != null && copy[idx].turnId !== ev.turn_id)
          ) {
            copy.push({
              id: `stream-${ev.session_id}-${ev.turn_id ?? Date.now()}`,
              role: "assistant",
              turnId: ev.turn_id ?? null,
              content: "",
              tools: [],
              source: "daemon",
              timestamp: new Date().toISOString(),
            });
            idx = copy.length - 1;
          }
          const msg = { ...copy[idx], tools: [...(copy[idx].tools ?? [])] };
          let t = msg.tools.find((c: DaemonToolCard) => (toolId ? c.id === toolId : true));
          if (!t) {
            t = { id: toolId || `tool-${msg.tools.length}`, name: toolName, input: "", output: "", status: "starting" };
            msg.tools.push(t);
          }
          if (ev.event_type === "tool_exec") t.status = "running";
          else if (ev.event_type === "tool_done") {
            t.output = String(p.output ?? "");
            t.error = typeof p.error === "string" ? p.error : null;
            t.status = t.error ? "error" : "done";
          }
          copy[idx] = msg;
          bgBufferRef.current[ev.session_id] = copy;
        } else if (ev.event_type === "error") {
          bgStateRef.current[ev.session_id] = "failed";
          const msg = String(p.message ?? "Daemon error");
          bgBufferRef.current[ev.session_id] = [
            ...buf,
            { id: `err-${Date.now()}`, role: "system", title: "Provider error", content: msg, ok: false, timestamp: new Date().toISOString() },
          ];
        } else if (ev.event_type === "interrupted") {
          bgStateRef.current[ev.session_id] = "cancelled";
        } else if (ev.event_type === "done" || ev.event_type === "turn_stopped") {
          bgStateRef.current[ev.session_id] = "completed";
          void refreshSharedSessions();
        }
        return;
      }

      setSnapshot((prev) => {
        const base: DaemonSessionSnapshot = prev ?? {
          session_id: ev.session_id,
          title: null,
          working_dir: null,
          provider: null,
          model: null,
          reasoning_effort: null,
          service_tier: null,
          transport: null,
          compaction_mode: null,
          context_cap: null,
          effective_budget: null,
          is_processing: false,
          connected: true,
          memory_enabled: null,
          swarm_enabled: null,
          autoreview_enabled: null,
          autojudge_enabled: null,
          agent_models: {},
          todos: null,
          side_panel: null,
          mcp_status: null,
          last_tokens: null,
          queued_interrupts: [],
          swarm_members: null,
          swarm_plan: null,
          last_error: null,
        };
        const next = { ...base };
        if (ev.event_type === "turn_started") {
          next.is_processing = true;
          next.last_error = null;
        } else if (ev.event_type === "done" || ev.event_type === "turn_stopped" || ev.event_type === "interrupted") {
          next.is_processing = false;
        } else if (ev.event_type === "model_changed") {
          const nextModel =
            typeof p.model === "string"
              ? p.model
              : typeof p.provider_model === "string"
                ? p.provider_model
                : null;
          const nextProv =
            typeof p.provider_name === "string"
              ? p.provider_name
              : typeof p.provider === "string"
                ? p.provider
                : null;
          if (nextModel) next.model = nextModel;
          if (nextProv) next.provider = nextProv;
          if (typeof p.reasoning_effort === "string") next.reasoning_effort = p.reasoning_effort;
          if (typeof p.error === "string" && p.error.trim()) {
            next.last_error = p.error;
          } else {
            next.last_error = null;
          }
        } else if (ev.event_type === "available_models_updated") {
          if (typeof p.provider_model === "string" && p.provider_model) {
            next.model = p.provider_model;
          }
          if (typeof p.provider_name === "string" && p.provider_name) {
            next.provider = p.provider_name;
          }
        } else if (ev.event_type === "reasoning_effort_changed") {
          if (typeof p.effort === "string") next.reasoning_effort = p.effort;
        } else if (ev.event_type === "service_tier_changed") {
          if (typeof p.service_tier === "string") next.service_tier = p.service_tier;
        } else if (ev.event_type === "transport_changed") {
          if (typeof p.transport === "string") next.transport = p.transport;
        } else if (ev.event_type === "compaction_mode_changed") {
          if (typeof p.mode === "string") next.compaction_mode = p.mode;
        } else if (ev.event_type === "context_cap_changed") {
          next.context_cap = typeof p.max_context_tokens === "number" ? p.max_context_tokens : null;
          next.effective_budget = typeof p.effective_budget === "number" ? p.effective_budget : null;
        } else if (ev.event_type === "session_renamed") {
          next.title = typeof p.title === "string" ? p.title : null;
        } else if (ev.event_type === "tokens") {
          next.last_tokens = p;
        } else if (ev.event_type === "todos") {
          next.todos = p;
        } else if (ev.event_type === "side_panel_state") {
          next.side_panel = p;
        } else if (ev.event_type === "mcp_ready" || ev.event_type === "mcp_status") {
          next.mcp_status = p;
        } else if (ev.event_type === "agent_models_changed" && p.overrides && typeof p.overrides === "object") {
          next.agent_models = p.overrides as Record<string, string>;
        } else if (ev.event_type === "swarm_status") {
          next.swarm_members = p;
        } else if (ev.event_type === "swarm_plan") {
          next.swarm_plan = p;
        } else if (ev.event_type === "error" && typeof p.message === "string") {
          next.last_error = p.message;
        } else if (ev.event_type === "status_detail") {
          const detail =
            typeof p.detail === "string"
              ? p.detail
              : typeof p.message === "string"
                ? p.message
                : null;
          if (detail && detail.trim()) next.last_status_detail = detail.trim();
        } else if (ev.event_type === "connection_closed") {
          next.connected = false;
          next.is_processing = false;
        }
        return next;
      });

      if (ev.event_type === "available_models_updated") {
        setModelCatalog((prev) => ({ ...(prev ?? {}), ...p }));
      } else if (ev.event_type === "model_changed") {
        if (typeof p.error === "string" && p.error.trim()) {
          setLastError(p.error);
        } else {
          setLastError(null);
        }
        void refreshCliStatus();
      } else if (ev.event_type === "soft_interrupt_queue") {
        const items = Array.isArray(p.items) ? p.items : Array.isArray(p.queue) ? p.queue : [];
        setQueuedFollowUps(items as Record<string, unknown>[]);
      } else if (ev.event_type === "stdin_request") {
        setPendingStdin({
          request_id: String(p.request_id ?? ""),
          prompt: typeof p.prompt === "string" ? p.prompt : undefined,
        });
      } else if (ev.event_type === "peer_user_message") {
        const content = String(p.content ?? "");
        if (content) {
          setMessages((prev) => [
            ...prev,
            {
              id: `peer-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
              role: "user",
              content,
              source: "peer_tui",
              timestamp: new Date().toISOString(),
            },
          ]);
        }
      } else if (ev.event_type === "turn_started") {
        for (const id of finalizeTimersRef.current) window.clearTimeout(id);
        finalizeTimersRef.current = [];
        setResponseState("starting");
        bgStateRef.current[ev.session_id] = "starting";
      } else if (ev.event_type === "text_delta" || ev.event_type === "text_replace") {
        const delta = String(p.text ?? "");
        if (!delta && ev.event_type === "text_delta") {
          // Ignore empty streaming chunks without terminating or overwriting the message.
          return;
        }
        if (delta.trim()) {
          setResponseState("streaming");
          bgStateRef.current[ev.session_id] = "streaming";
        }
        setMessages((prev) => {
          const last = prev[prev.length - 1];
          const sameTurn =
            last &&
            last.role === "assistant" &&
            last.source === "daemon" &&
            (ev.turn_id == null || last.turnId == null || last.turnId === ev.turn_id);
          if (sameTurn) {
            const nextContent =
              ev.event_type === "text_replace"
                ? delta
                : last.content === delta && delta.length > 16
                  ? last.content
                  : last.content + delta;
            const updated = {
              ...last,
              turnId: ev.turn_id ?? last.turnId,
              content: nextContent,
            };
            return [...prev.slice(0, -1), updated];
          }
          return [
            ...prev,
            {
              id: `stream-${ev.session_id}-${ev.turn_id ?? Date.now()}`,
              role: "assistant",
              turnId: ev.turn_id ?? null,
              content: delta,
              source: "daemon",
              timestamp: new Date().toISOString(),
            },
          ];
        });
      } else if (ev.event_type === "reasoning_delta") {
        const r = String(p.text ?? "");
        setMessages((prev) => {
          const last = prev[prev.length - 1];
          if (last && last.role === "assistant" && last.source === "daemon") {
            return [...prev.slice(0, -1), { ...last, reasoning: (last.reasoning ?? "") + r, reasoningDone: false }];
          }
          return [
            ...prev,
            {
              id: `stream-${ev.turn_id ?? Date.now()}`,
              role: "assistant",
              content: "",
              reasoning: r,
              reasoningDone: false,
              source: "daemon",
              timestamp: new Date().toISOString(),
            },
          ];
        });
      } else if (ev.event_type === "reasoning_done") {
        setMessages((prev) => {
          const last = prev[prev.length - 1];
          if (last && last.role === "assistant") {
            return [...prev.slice(0, -1), { ...last, reasoningDone: true }];
          }
          return prev;
        });
      } else if (ev.event_type === "tool_start" || ev.event_type === "tool_exec" || ev.event_type === "tool_input" || ev.event_type === "tool_done") {
        setResponseState("executing_tools");
        bgStateRef.current[ev.session_id] = "executing_tools";
        const toolId = String(p.id ?? p.call_id ?? "");
        const toolName = String(p.name ?? "tool");
        setMessages((prev) => {
          const copy = [...prev];
          let idx = copy.length - 1;
          if (
            idx < 0 ||
            copy[idx].role !== "assistant" ||
            copy[idx].source !== "daemon" ||
            (ev.turn_id != null && copy[idx].turnId != null && copy[idx].turnId !== ev.turn_id)
          ) {
            copy.push({
              id: `stream-${ev.session_id}-${ev.turn_id ?? Date.now()}`,
              role: "assistant",
              turnId: ev.turn_id ?? null,
              content: "",
              tools: [],
              source: "daemon",
              timestamp: new Date().toISOString(),
            });
            idx = copy.length - 1;
          }
          const msg = { ...copy[idx], tools: [...(copy[idx].tools ?? [])] };
          let t = msg.tools.find((c: DaemonToolCard) => (toolId ? c.id === toolId : true));
          if (!t && ev.event_type !== "tool_input") {
            t = { id: toolId || `tool-${msg.tools.length}`, name: toolName, input: "", output: "", status: "starting" };
            msg.tools.push(t);
          } else if (!t && msg.tools.length > 0) {
            t = msg.tools[msg.tools.length - 1];
          }
          if (t) {
            if (ev.event_type === "tool_input") {
              t.input += String(p.delta ?? "");
            } else if (ev.event_type === "tool_exec") {
              t.status = "running";
            } else if (ev.event_type === "tool_done") {
              t.output = String(p.output ?? "");
              t.error = typeof p.error === "string" ? p.error : null;
              t.status = t.error ? "error" : "done";
            }
          }
          copy[idx] = msg;
          return copy;
        });
      } else if (ev.event_type === "side_pane_images" || ev.event_type === "generated_image") {
        const imgs = Array.isArray(p.images)
          ? (p.images as DaemonChatItem["images"])
          : p.data
            ? [{ media_type: String(p.media_type ?? "image/png"), data: String(p.data), label: typeof p.label === "string" ? p.label : undefined }]
            : [];
        if (imgs && imgs.length > 0) {
          setMessages((prev) => {
            const last = prev[prev.length - 1];
            if (last && last.role === "assistant") {
              return [...prev.slice(0, -1), { ...last, images: [...(last.images ?? []), ...imgs] }];
            }
            return [...prev, { id: `img-${Date.now()}`, role: "assistant", content: "", images: imgs, source: "daemon" }];
          });
        }
      } else if (ev.event_type === "error") {
        setResponseState("failed");
        bgStateRef.current[ev.session_id] = "failed";
        const msg = String(p.message ?? "Daemon error");
        setLastError(msg);
        setMessages((prev) => [
          ...prev,
          { id: `err-${Date.now()}`, role: "system", title: "Provider error", content: msg, ok: false, timestamp: new Date().toISOString() },
        ]);
      } else if (ev.event_type === "interrupted") {
        setResponseState("cancelled");
        bgStateRef.current[ev.session_id] = "cancelled";
      } else if (ev.event_type === "turn_stopped" || ev.event_type === "done" || ev.event_type === "session_renamed") {
        void refreshSharedSessions();
        if (ev.event_type === "done" || ev.event_type === "turn_stopped") {
          for (const id of finalizeTimersRef.current) window.clearTimeout(id);
          finalizeTimersRef.current = [];
          if (lastTurnHasAssistantText(messagesRef.current)) {
            setResponseState("completed");
            bgStateRef.current[ev.session_id] = "completed";
          } else {
            // Bounded finalizing retries so slightly delayed daemon history flushes land automatically
            // without wiping already-buffered text.
            setResponseState("finalizing");
            const sidSync = ev.session_id;
            const delays = [250, 750, 1600];
            delays.forEach((delay, idx) => {
              const t = window.setTimeout(() => {
                if (activeSidRef.current !== sidSync) return;
                if (lastTurnHasAssistantText(messagesRef.current)) {
                  setResponseState("completed");
                  bgStateRef.current[sidSync] = "completed";
                  return;
                }
                void alphaIpc
                  .daemonGetHistory(sidSync)
                  .then((h) => {
                    if (activeSidRef.current !== sidSync) return;
                    const norm = normalizeHistoryMessages(h);
                    if (lastTurnHasAssistantText(norm)) {
                      setMessages(norm);
                      setResponseState("completed");
                      bgStateRef.current[sidSync] = "completed";
                    } else if (idx === delays.length - 1) {
                      setResponseState("completed");
                      bgStateRef.current[sidSync] = "completed";
                    }
                  })
                  .catch(() => {
                    if (idx === delays.length - 1) setResponseState("completed");
                  });
              }, delay);
              finalizeTimersRef.current.push(t);
            });
          }
        }
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [refreshSharedSessions]);

  const attachSession = useCallback(
    async (opts?: { workingDir?: string | null; targetSessionId?: string | null; autoStart?: boolean }) => {
      if (!isTauriRuntime()) return null;
      setAttaching(true);
      setLastError(null);
      try {
        const res = await alphaIpc.daemonAttachSession({
          workingDir: opts?.workingDir ?? null,
          targetSessionId: opts?.targetSessionId ?? null,
          allowTakeover: true,
          autoStart: opts?.autoStart ?? true,
        });
        setDaemonReady(true);
        // Update ref synchronously BEFORE returning so immediate sendDaemonMessage()
        // never drops turn_started / text_delta events waiting for React's next effect.
        activeSidRef.current = res.session_id;
        setActiveDaemonSessionId(res.session_id);
        const hist = (res.history ?? {}) as Record<string, unknown>;
        const cat = (res.model_catalog ?? {}) as Record<string, unknown>;
        const seededSnapshot: DaemonSessionSnapshot = {
          ...res.snapshot,
          is_processing: Boolean(
            res.snapshot.is_processing || hist.is_processing || hist.pending_turn
          ),
          model:
            res.snapshot.model ||
            (typeof hist.provider_model === "string" ? hist.provider_model : null) ||
            (typeof cat.provider_model === "string" ? cat.provider_model : null),
          provider:
            res.snapshot.provider ||
            (typeof hist.provider_name === "string" ? hist.provider_name : null) ||
            (typeof cat.provider_name === "string" ? cat.provider_name : null),
        };
        setSnapshot(seededSnapshot);
        const histMsgs = normalizeHistoryMessages(res.history);
        const bufferedMsgs = bgBufferRef.current[res.session_id] ?? [];
        const histLastOk = lastTurnHasAssistantText(histMsgs);
        const bufLastOk = lastTurnHasAssistantText(bufferedMsgs);
        // Check the LAST turn (not `.some()` across older history) so a newly streamed reply
        // buffered while switching tabs is never wiped out by a lagging history snapshot.
        setMessages(!histLastOk && bufLastOk ? bufferedMsgs : histMsgs);
        setResponseState(
          seededSnapshot.is_processing
            ? bgStateRef.current[res.session_id] ?? "starting"
            : bgStateRef.current[res.session_id] ?? (histLastOk || bufLastOk ? "completed" : "idle")
        );
        setModelCatalog(res.model_catalog);
        setTools(res.tools ?? []);
        setPendingStdin(null);
        setQueuedFollowUps([]);
        void refreshSharedSessions();
        void alphaIpc.daemonAccountUsage(res.session_id).then(setAccountUsage).catch(() => {});
        return res.session_id;
      } catch (e) {
        setLastError(String(e));
        setDaemonReady(false);
        return null;
      } finally {
        setAttaching(false);
      }
    },
    [refreshSharedSessions]
  );

  const detachActiveSession = useCallback(async () => {
    const sid = activeSidRef.current;
    if (sid) {
      await alphaIpc.daemonDetachSession(sid).catch(() => {});
    }
    setActiveDaemonSessionIdSync(null);
    setSnapshot(null);
    setMessages([]);
    void refreshSharedSessions();
  }, [refreshSharedSessions, setActiveDaemonSessionIdSync]);

  const sendDaemonMessage = useCallback(
    async (opts: { content: string; images?: [string, string][]; activeSkill?: string | null; workingDir?: string | null }) => {
      let sid = activeSidRef.current;
      if (!sid) {
        sid = await attachSession({ workingDir: opts.workingDir ?? null, autoStart: true });
        if (!sid) return false;
      }
      // Optimistically render user prompt locally (peer_user_message is only emitted to *other* clients).
      setResponseState("queued");
      if (sid) bgStateRef.current[sid] = "queued";
      setMessages((prev) => [
        ...prev,
        {
          id: `user-${Date.now()}`,
          role: "user",
          content: opts.content,
          images: opts.images?.map(([media_type, data]) => ({ media_type, data })),
          source: "local",
          timestamp: new Date().toISOString(),
        },
      ]);
      try {
        await alphaIpc.daemonSendMessage({
          sessionId: sid,
          content: opts.content,
          images: opts.images,
          activeSkill: opts.activeSkill ?? null,
        });
        return true;
      } catch (e) {
        setLastError(String(e));
        return false;
      }
    },
    [attachSession]
  );

  const softInterrupt = useCallback(async (content: string, images?: [string, string][], urgent = false) => {
    const sid = activeSidRef.current;
    if (!sid) return false;
    try {
      const clientId = `desktop-${Date.now()}`;
      await alphaIpc.daemonSoftInterrupt({ sessionId: sid, content, images, urgent, clientId });
      setQueuedFollowUps((prev) => [...prev, { client_id: clientId, content, urgent }]);
      return true;
    } catch (e) {
      setLastError(String(e));
      return false;
    }
  }, []);

  const cancelSoftInterrupts = useCallback(async (clientIds?: string[]) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonCancelSoftInterrupts(sid, clientIds ?? null).catch(() => {});
    if (!clientIds) setQueuedFollowUps([]);
    else setQueuedFollowUps((prev) => prev.filter((q) => !clientIds.includes(String(q.client_id ?? ""))));
  }, []);

  const cancelGeneration = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonCancelSession(sid).catch((e) => setLastError(String(e)));
  }, []);

  const backgroundRunningTool = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonBackgroundTool(sid).catch((e) => setLastError(String(e)));
  }, []);

  const submitStdin = useCallback(async (input: string) => {
    const sid = activeSidRef.current;
    if (!sid || !pendingStdin) return;
    await alphaIpc.daemonStdinResponse(sid, pendingStdin.request_id, input).catch((e) => setLastError(String(e)));
    setPendingStdin(null);
  }, [pendingStdin]);

  const runSlash = useCallback(async (rawInput: string, projectId?: string | null) => {
    if (!isTauriRuntime()) return null;
    try {
      const out = await alphaIpc.runSlashCommand({
        sessionId: activeSidRef.current,
        projectId: projectId ?? null,
        rawInput,
      });
      if (out.handled && out.kind !== "agent_prompt") {
        setMessages((prev) => [
          ...prev,
          {
            id: `cmd-${Date.now()}`,
            role: out.kind === "shell_output" ? "shell" : "command",
            command: out.command,
            title: out.title,
            content: out.message,
            ok: out.ok,
            timestamp: new Date().toISOString(),
          },
        ]);
      }
      if (out.ui_action?.action === "refresh_history") {
        void refreshHistory();
      } else if (out.ui_action?.action === "open_inspector" && out.ui_action.target) {
        openInspectorTab(out.ui_action.target as InspectorTab);
      } else if (out.ui_action?.action === "switch_session" && out.ui_action.target) {
        await attachSession({ targetSessionId: out.ui_action.target });
        const initPrompt = out.ui_action.payload?.initial_prompt;
        if (typeof initPrompt === "string" && initPrompt.trim()) {
          await sendDaemonMessage({ content: initPrompt });
        }
      }
      return out;
    } catch (e) {
      setLastError(String(e));
      return null;
    }
  }, [attachSession, openInspectorTab, refreshHistory, sendDaemonMessage]);

  const setModel = useCallback(
    async (model: string) => {
      let sid = activeSidRef.current;
      if (!sid && isTauriRuntime()) {
        sid = await attachSession({ autoStart: true });
      }
      if (!sid) return { ok: false, error: "Alpha Engine is not attached." };
      try {
        const resp = (await alphaIpc.daemonSetModel(sid, model)) as Record<string, unknown>;
        const newModel =
          typeof resp?.model === "string" && resp.model ? resp.model : model;
        const newProvider =
          typeof resp?.provider_name === "string"
            ? resp.provider_name
            : typeof resp?.provider === "string"
              ? resp.provider
              : undefined;
        setSnapshot((prev) =>
          prev
            ? {
                ...prev,
                model: newModel,
                provider: newProvider ?? prev.provider,
                last_error: null,
              }
            : prev
        );
        setLastError(null);
        void alphaIpc.daemonGetModelCatalog(sid, true).then(setModelCatalog).catch(() => {});
        void refreshCliStatus();
        return { ok: true, model: newModel, provider: newProvider };
      } catch (e) {
        const msg = String(e);
        setLastError(msg);
        return { ok: false, error: msg };
      }
    },
    [attachSession, refreshCliStatus]
  );

  const setRoute = useCallback(
    async (route: {
      model: string;
      providerLabel: string;
      apiMethod: string;
      detail?: string | null;
    }) => {
      let sid = activeSidRef.current;
      if (!sid && isTauriRuntime()) {
        sid = await attachSession({ autoStart: true });
      }
      if (!sid) return { ok: false, error: "Alpha Engine is not attached." };
      try {
        const resp = (await alphaIpc.daemonSetRoute({
          sessionId: sid,
          model: route.model,
          providerLabel: route.providerLabel,
          apiMethod: route.apiMethod,
          detail: route.detail ?? null,
        })) as Record<string, unknown>;
        const newModel =
          typeof resp?.model === "string" && resp.model ? resp.model : route.model;
        const newProvider =
          typeof resp?.provider_name === "string"
            ? resp.provider_name
            : typeof resp?.provider === "string"
              ? resp.provider
              : route.providerLabel;
        setSnapshot((prev) =>
          prev
            ? {
                ...prev,
                model: newModel,
                provider: newProvider,
                last_error: null,
              }
            : prev
        );
        setLastError(null);
        void alphaIpc.daemonGetModelCatalog(sid, true).then(setModelCatalog).catch(() => {});
        void refreshCliStatus();
        return { ok: true, model: newModel, provider: newProvider };
      } catch (e) {
        const msg = String(e);
        setLastError(msg);
        return { ok: false, error: msg };
      }
    },
    [attachSession, refreshCliStatus]
  );

  const connectProviderCli = useCallback(
    async (
      providerId: "openai" | "antigravity" | "claude" | "copilot" | "kilo" | "kimi" | "kiro",
      workingDir?: string | null
    ): Promise<{ ok: boolean; message: string }> => {
      if (!isTauriRuntime()) {
        return { ok: false, message: "Desktop Tauri runtime required." };
      }
      try {
        let sid = activeSidRef.current;
        if (!sid) {
          sid = await attachSession({ workingDir: workingDir ?? null, autoStart: true });
        }
        if (!sid) {
          return {
            ok: false,
            message: "Could not start or attach to `alpha serve`. Verify `alpha` binary is available.",
          };
        }
        let cat = await alphaIpc.daemonGetModelCatalog(sid, true).catch(() => null);
        if (cat) setModelCatalog(cat);

        const matchRoute = (r: Record<string, unknown>) => {
          const prov = String(r.provider ?? "").toLowerCase();
          const method = String(r.api_method ?? "").toLowerCase();
          if (providerId === "antigravity") {
            return (
              prov.includes("antigravity") ||
              method.includes("antigravity") ||
              method === "https" ||
              prov === "agy"
            );
          }
          if (providerId === "claude") {
            return (
              method.includes("claude") ||
              method.includes("anthropic") ||
              prov.includes("claude") ||
              prov.includes("anthropic")
            );
          }
          if (providerId === "copilot") {
            return method.includes("copilot") || prov.includes("copilot");
          }
          if (providerId === "kilo") {
            return method.includes("kilo") || prov.includes("kilo");
          }
          if (providerId === "kimi") {
            return method.includes("kimi") || prov.includes("kimi");
          }
          if (providerId === "kiro") {
            return method.includes("kiro") || prov.includes("kiro");
          }
          return (
            method.includes("openai-oauth") ||
            prov === "openai" ||
            prov.includes("chatgpt") ||
            prov.includes("codex")
          );
        };

        let routes = Array.isArray(cat?.available_model_routes)
          ? (cat?.available_model_routes as Record<string, unknown>[])
          : [];
        let chosen =
          routes.find((r) => r.available !== false && matchRoute(r)) ??
          routes.find((r) => matchRoute(r));

        if (!chosen) {
          await alphaIpc.daemonRefreshModels(sid).catch(() => {});
          cat = await alphaIpc.daemonGetModelCatalog(sid, true).catch(() => null);
          if (cat) setModelCatalog(cat);
          routes = Array.isArray(cat?.available_model_routes)
            ? (cat?.available_model_routes as Record<string, unknown>[])
            : [];
          chosen =
            routes.find((r) => r.available !== false && matchRoute(r)) ??
            routes.find((r) => matchRoute(r));
        }

        if (chosen) {
          const model = String(chosen.model ?? "");
          const providerLabel = String(chosen.provider ?? providerId);
          const apiMethod = String(
            chosen.api_method ??
              (providerId === "antigravity"
                ? "antigravity"
                : providerId === "claude"
                  ? "claude-oauth"
                  : providerId === "copilot"
                    ? "copilot"
                    : providerId === "kilo"
                      ? "kilo-acp"
                      : providerId === "kimi"
                        ? "kimi-acp"
                        : providerId === "kiro"
                          ? "kiro-cli"
                          : "openai-oauth")
          );
          const detail = typeof chosen.detail === "string" ? chosen.detail : "";
          const resp = (await alphaIpc.daemonSetRoute({
            sessionId: sid,
            model,
            providerLabel,
            apiMethod,
            detail,
          })) as Record<string, unknown>;
          const switchedModel =
            typeof resp?.model === "string" && resp.model ? resp.model : model;
          const switchedProvider =
            typeof resp?.provider_name === "string"
              ? resp.provider_name
              : typeof resp?.provider === "string"
                ? resp.provider
                : providerLabel;
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  model: switchedModel,
                  provider: switchedProvider,
                  last_error: null,
                }
              : prev
          );
          void alphaIpc.daemonGetModelCatalog(sid, true).then(setModelCatalog).catch(() => {});
          await refreshCliStatus();
          return {
            ok: true,
            message: `Switched live session to ${switchedProvider} (${switchedModel}).`,
          };
        }

        await refreshCliStatus();
        return {
          ok: false,
          message: `No live ${providerId} route available yet. Click Login to sign in, then Refresh.`,
        };
      } catch (err) {
        const msg = String(err);
        setLastError(msg);
        return { ok: false, message: msg };
      }
    },
    [attachSession, refreshCliStatus]
  );

  // Auto-attach once to the shared `alpha serve` TUI engine on Desktop startup
  // so ChatGPT CLI (`openai` OAuth) and Antigravity CLI (`agy` ACP) work
  // immediately inside the normal GUI without requiring a manual connect click.
  useEffect(() => {
    if (!isTauriRuntime() || autoBootAttemptedRef.current) return;
    autoBootAttemptedRef.current = true;
    void attachSession({ autoStart: true }).then(() => {
      void refreshCliStatus();
    });
  }, [attachSession, refreshCliStatus]);

  const setEffort = useCallback(async (effort: string) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonSetReasoningEffort(sid, effort).catch((e) => setLastError(String(e)));
  }, []);

  const setServiceTier = useCallback(async (tier: string) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonSetServiceTier(sid, tier).catch((e) => setLastError(String(e)));
  }, []);

  const setContextCap = useCallback(async (cap: number | null) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonSetContextCap(sid, cap).catch((e) => setLastError(String(e)));
  }, []);

  const setCompactionMode = useCallback(async (mode: string) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonSetCompactionMode(sid, mode).catch((e) => setLastError(String(e)));
  }, []);

  const toggleTool = useCallback(async (name: string, enabled: boolean) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    const nextDisabled = enabled
      ? disabledTools.filter((t) => t !== name)
      : Array.from(new Set([...disabledTools, name]));
    setDisabledTools(nextDisabled);
    await alphaIpc.daemonConfigureTools({ sessionId: sid, disabled: nextDisabled }).catch((e) => setLastError(String(e)));
    void refreshTools();
  }, [disabledTools, refreshTools]);

  const patchConfig = useCallback(async (patches: ConfigPatchEntry[]) => {
    try {
      const snap = await alphaIpc.saveAlphaConfigPatch(patches);
      setAlphaConfig(snap);
      return snap;
    } catch (e) {
      setLastError(String(e));
      return null;
    }
  }, []);

  const forkActive = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return null;
    try {
      const res = await alphaIpc.daemonSplitSession(sid);
      const newId = String(res.new_session_id ?? res.session_id ?? "");
      await refreshSharedSessions();
      if (newId) await attachSession({ targetSessionId: newId });
      return newId || null;
    } catch (e) {
      setLastError(String(e));
      return null;
    }
  }, [attachSession, refreshSharedSessions]);

  const transferActive = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return null;
    try {
      const res = await alphaIpc.daemonTransferSession(sid);
      const newId = String(res.new_session_id ?? res.session_id ?? "");
      await refreshSharedSessions();
      if (newId) await attachSession({ targetSessionId: newId });
      return newId || null;
    } catch (e) {
      setLastError(String(e));
      return null;
    }
  }, [attachSession, refreshSharedSessions]);

  const compactActive = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonCompact(sid).catch((e) => setLastError(String(e)));
  }, []);

  const rewindTo = useCallback(async (messageIndex: number) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonRewind(sid, messageIndex).catch((e) => setLastError(String(e)));
    setCanUndoRewind(true);
    await refreshHistory();
  }, [refreshHistory]);

  const undoRewind = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonRewindUndo(sid).catch((e) => setLastError(String(e)));
    setCanUndoRewind(false);
    await refreshHistory();
  }, [refreshHistory]);

  const renameActive = useCallback(async (title: string | null) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonRenameSession(sid, title).catch((e) => setLastError(String(e)));
    void refreshSharedSessions();
  }, [refreshSharedSessions]);

  const bookmarkActive = useCallback(async (saved: boolean, label?: string | null) => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonSetSessionSaved(sid, saved, label ?? null).catch((e) => setLastError(String(e)));
    void refreshSharedSessions();
  }, [refreshSharedSessions]);

  const clearActive = useCallback(async () => {
    const sid = activeSidRef.current;
    if (!sid) return;
    await alphaIpc.daemonClearSession(sid).catch((e) => setLastError(String(e)));
    setMessages([]);
  }, []);

  const value = useMemo<DaemonStoreValue>(
    () => ({
      daemonReady,
      attaching,
      sharedSessions,
      activeDaemonSessionId,
      snapshot,
      messages,
      modelCatalog,
      tools,
      disabledTools,
      slashCommands,
      skills,
      alphaConfig,
      accountUsage,
      cliStatus,
      pendingStdin,
      queuedFollowUps,
      canUndoRewind,
      responseState,
      inspectorOpen,
      setInspectorOpen,
      inspectorTab,
      setInspectorTab,
      openInspectorTab,
      lastError,
      refreshSharedSessions,
      attachSession,
      detachActiveSession,
      sendDaemonMessage,
      softInterrupt,
      cancelSoftInterrupts,
      cancelGeneration,
      backgroundRunningTool,
      submitStdin,
      runSlash,
      setModel,
      setRoute,
      refreshCliStatus,
      connectProviderCli,
      setEffort,
      setServiceTier,
      setContextCap,
      setCompactionMode,
      refreshCatalog,
      refreshUsage,
      refreshTools,
      toggleTool,
      refreshConfig,
      patchConfig,
      refreshSkillsAndCommands,
      forkActive,
      transferActive,
      compactActive,
      rewindTo,
      undoRewind,
      renameActive,
      bookmarkActive,
      clearActive,
      refreshHistory,
      appendCard,
      setActiveDaemonSessionId: setActiveDaemonSessionIdSync,
    }),
    [
      daemonReady, attaching, sharedSessions, activeDaemonSessionId, snapshot, messages,
      modelCatalog, tools, disabledTools, slashCommands, skills, alphaConfig, accountUsage,
      cliStatus, pendingStdin, queuedFollowUps, canUndoRewind, responseState, inspectorOpen, inspectorTab, openInspectorTab,
      lastError, refreshSharedSessions, attachSession, detachActiveSession, sendDaemonMessage,
      softInterrupt, cancelSoftInterrupts, cancelGeneration, backgroundRunningTool, submitStdin,
      runSlash, setModel, setRoute, refreshCliStatus, connectProviderCli, setEffort, setServiceTier, setContextCap, setCompactionMode,
      refreshCatalog, refreshUsage, refreshTools, toggleTool, refreshConfig, patchConfig,
      refreshSkillsAndCommands, forkActive, transferActive, compactActive, rewindTo, undoRewind,
      renameActive, bookmarkActive, clearActive, refreshHistory, appendCard, setActiveDaemonSessionIdSync,
    ]
  );

  return <DaemonStoreContext.Provider value={value}>{children}</DaemonStoreContext.Provider>;
}

export function useDaemonStore(): DaemonStoreValue {
  const ctx = useContext(DaemonStoreContext);
  if (!ctx) {
    throw new Error("useDaemonStore must be used inside DaemonStoreProvider");
  }
  return ctx;
}
