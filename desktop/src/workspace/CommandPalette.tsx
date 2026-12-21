import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowLeftRight,
  Eye,
  Folder,
  FolderCode,
  Gamepad2,
  GitBranch,
  MessageSquare,
  Palette,
  PanelLeft,
  PanelRight,
  Plus,
  RotateCcw,
  Search,
  Settings,
  Sparkles,
  Terminal,
  Users,
} from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { useLayout, type WorkspaceMode } from "../lib/layout-store";
import { useTheme } from "../lib/theme";
import { cn } from "../lib/utils";

interface PaletteAction {
  id: string;
  group: string;
  label: string;
  hint?: string;
  icon: React.ReactNode;
  run: () => void | Promise<void>;
}

const MODE_ACTIONS: { id: WorkspaceMode; label: string; icon: React.ReactNode }[] = [
  { id: "chat", label: "Mode: Chat Workspace", icon: <MessageSquare className="h-3.5 w-3.5" /> },
  { id: "swarm", label: "Mode: Alpha Swarm", icon: <Users className="h-3.5 w-3.5" /> },
  { id: "workflow", label: "Mode: Workflow DAG Canvas", icon: <GitBranch className="h-3.5 w-3.5" /> },
  { id: "vision", label: "Mode: Alpha Vision", icon: <Eye className="h-3.5 w-3.5" /> },
  { id: "project", label: "Mode: Project Files, Git & Worktrees", icon: <FolderCode className="h-3.5 w-3.5" /> },
];

export function CommandPalette() {
  const {
    commandPaletteOpen,
    setCommandPaletteOpen,
    projects,
    setActiveProjectId,
    conversations,
    selectConversation,
    createNewChat,
    activeProjectId,
    setComposerPrefill,
  } = useAppStore();
  const daemon = useDaemonStore();
  const {
    toggleLeftCollapsed,
    toggleRightCollapsed,
    toggleSwappedSides,
    resetLayout,
    openSettings,
    arcadeEnabled,
    setArcadeEnabled,
    setWorkspaceMode,
    openRightTab,
  } = useLayout();
  const { presets, applyPreset } = useTheme();
  const reduced = useReducedMotion();

  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (commandPaletteOpen) {
      setQuery("");
      setSelectedIdx(0);
      window.setTimeout(() => inputRef.current?.focus(), 10);
    }
  }, [commandPaletteOpen]);

  const actions = useMemo<PaletteAction[]>(() => {
    return [
      {
        id: "new-session",
        group: "Actions",
        label: "New Session",
        hint: "Ctrl+N",
        icon: <Plus className="h-3.5 w-3.5" />,
        run: async () => {
          setWorkspaceMode("chat");
          if (daemon.daemonReady) {
            await daemon.attachSession({ autoStart: true });
          } else {
            await createNewChat({ projectId: activeProjectId });
          }
        },
      },
      ...MODE_ACTIONS.map((m) => ({
        id: `mode-${m.id}`,
        group: "Workspaces",
        label: m.label,
        icon: m.icon,
        run: () => setWorkspaceMode(m.id),
      })),
      {
        id: "tab-logs",
        group: "Inspector",
        label: "Open Logs & Diagnostics Tab",
        icon: <Terminal className="h-3.5 w-3.5" />,
        run: () => openRightTab("logs"),
      },
      {
        id: "tab-diffs",
        group: "Inspector",
        label: "Open Git Diffs Tab",
        icon: <GitBranch className="h-3.5 w-3.5" />,
        run: () => openRightTab("diffs"),
      },
      {
        id: "tab-access",
        group: "Inspector",
        label: "Open Access, Permissions & MCP Tab",
        icon: <Sparkles className="h-3.5 w-3.5" />,
        run: () => openRightTab("permissions"),
      },
      {
        id: "toggle-left",
        group: "Layout",
        label: "Toggle Sidebar Rail",
        hint: "Ctrl+B",
        icon: <PanelLeft className="h-3.5 w-3.5" />,
        run: () => toggleLeftCollapsed(),
      },
      {
        id: "toggle-right",
        group: "Layout",
        label: "Toggle Context Panel",
        hint: "Ctrl+I",
        icon: <PanelRight className="h-3.5 w-3.5" />,
        run: () => toggleRightCollapsed(),
      },
      {
        id: "swap-panels",
        group: "Layout",
        label: "Swap Sidebar & Context Panel Sides",
        icon: <ArrowLeftRight className="h-3.5 w-3.5" />,
        run: () => toggleSwappedSides(),
      },
      {
        id: "reset-layout",
        group: "Layout",
        label: "Reset Panel Layout",
        icon: <RotateCcw className="h-3.5 w-3.5" />,
        run: () => resetLayout(),
      },
      {
        id: "toggle-arcade",
        group: "Layout",
        label: arcadeEnabled
          ? "Disable Auto Arcade During Generation"
          : "Enable Auto Arcade During Generation",
        icon: <Gamepad2 className="h-3.5 w-3.5" />,
        run: () => setArcadeEnabled(!arcadeEnabled),
      },
      {
        id: "open-settings",
        group: "Settings",
        label: "Open Settings & Palette Customizer",
        hint: "Ctrl+,",
        icon: <Settings className="h-3.5 w-3.5" />,
        run: () => openSettings("appearance"),
      },
      {
        id: "open-models",
        group: "Settings",
        label: "Manage Models, Custom Providers & Keys",
        icon: <Settings className="h-3.5 w-3.5" />,
        run: () => openSettings("models"),
      },
      ...presets.map((p) => ({
        id: `preset-${p.id}`,
        group: "Palette Presets",
        label: `Theme: ${p.name}`,
        hint: p.baseMode,
        icon: <Palette className="h-3.5 w-3.5" />,
        run: () => applyPreset(p.id),
      })),
      ...daemon.slashCommands.slice(0, 45).map((cmd) => ({
        id: `slash-${cmd.name}`,
        group: `TUI /${cmd.category || "command"}`,
        label: `/${cmd.name}${cmd.args_hint ? ` ${cmd.args_hint}` : ""}`,
        hint: cmd.description.slice(0, 42),
        icon: <Terminal className="h-3.5 w-3.5" />,
        run: () => {
          setWorkspaceMode("chat");
          setComposerPrefill(`/${cmd.name} `);
        },
      })),
      ...daemon.skills.slice(0, 20).map((sk) => ({
        id: `skill-${sk.name}`,
        group: "Skills",
        label: `/skill ${sk.name}`,
        hint: sk.scope,
        icon: <Sparkles className="h-3.5 w-3.5" />,
        run: () => {
          setWorkspaceMode("chat");
          setComposerPrefill(`/skill ${sk.name} `);
        },
      })),
      ...projects
        .filter((p) => !p.archived)
        .slice(0, 12)
        .map((p) => ({
          id: `proj-${p.id}`,
          group: "Projects",
          label: p.name,
          hint: p.branch ?? undefined,
          icon: <Folder className="h-3.5 w-3.5" />,
          run: () => setActiveProjectId(p.id),
        })),
      ...daemon.sharedSessions.slice(0, 12).map((s) => ({
        id: `dsess-${s.id}`,
        group: "TUI Sessions",
        label: s.title || s.id.slice(0, 8),
        hint: s.model ?? undefined,
        icon: <Terminal className="h-3.5 w-3.5" />,
        run: async () => {
          setWorkspaceMode("chat");
          await daemon.attachSession({ targetSessionId: s.id });
        },
      })),
      ...conversations.slice(0, 12).map((c) => ({
        id: `conv-${c.id}`,
        group: "Conversations",
        label: c.title || "Untitled",
        hint: c.model_id ?? undefined,
        icon: <MessageSquare className="h-3.5 w-3.5" />,
        run: async () => {
          setWorkspaceMode("chat");
          daemon.setActiveDaemonSessionId(null);
          await selectConversation(c.id);
        },
      })),
    ];
  }, [
    daemon,
    createNewChat,
    activeProjectId,
    toggleLeftCollapsed,
    toggleRightCollapsed,
    toggleSwappedSides,
    resetLayout,
    arcadeEnabled,
    setArcadeEnabled,
    openSettings,
    presets,
    applyPreset,
    projects,
    setActiveProjectId,
    conversations,
    selectConversation,
    setWorkspaceMode,
    openRightTab,
    setComposerPrefill,
  ]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return actions.slice(0, 40);
    return actions
      .filter(
        (a) =>
          a.label.toLowerCase().includes(q) ||
          a.group.toLowerCase().includes(q) ||
          (a.hint ?? "").toLowerCase().includes(q)
      )
      .slice(0, 50);
  }, [actions, query]);

  const safeIdx = Math.min(selectedIdx, Math.max(0, filtered.length - 1));

  const execute = (item: PaletteAction) => {
    setCommandPaletteOpen(false);
    void item.run();
  };

  return (
    <AnimatePresence>
      {commandPaletteOpen && (
        <motion.div
          initial={reduced ? false : { opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={reduced ? undefined : { opacity: 0 }}
          transition={{ duration: 0.14 }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setCommandPaletteOpen(false);
          }}
          className="fixed inset-0 z-50 flex items-start justify-center bg-black/40 px-4 pt-[10vh]"
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label="Command palette"
            initial={reduced ? false : { opacity: 0, scale: 0.98, y: -6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, scale: 0.98, y: -4 }}
            transition={{ duration: 0.14 }}
            className="swiss-popover w-full max-w-[620px] overflow-hidden"
          >
            <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-4 py-3.5">
              <Search className="h-4 w-4 text-[var(--accent)]" />
              <input
                ref={inputRef}
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setSelectedIdx(0);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Escape") setCommandPaletteOpen(false);
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setSelectedIdx((i) => Math.min(filtered.length - 1, i + 1));
                  }
                  if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setSelectedIdx((i) => Math.max(0, i - 1));
                  }
                  if (e.key === "Enter" && filtered[safeIdx]) {
                    e.preventDefault();
                    execute(filtered[safeIdx]);
                  }
                }}
                placeholder="Search modes, /commands, skills, workflows, sessions, or themes…"
                className="flex-1 bg-transparent text-[13.5px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)]/80 focus:outline-none"
              />
              <kbd className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                Esc
              </kbd>
            </div>

            <div className="max-h-[400px] overflow-y-auto p-1.5">
              {filtered.length === 0 ? (
                <div className="py-10 text-center text-[12.5px] text-[var(--text-secondary)]">
                  No matching commands, modes, or sessions.
                </div>
              ) : (
                filtered.map((item, idx) => (
                  <button
                    key={item.id}
                    type="button"
                    onMouseEnter={() => setSelectedIdx(idx)}
                    onClick={() => execute(item)}
                    className={cn(
                      "flex w-full items-center justify-between gap-3 px-3 py-2 text-left cursor-pointer",
                      idx === safeIdx
                        ? "bg-[var(--accent-soft)] text-[var(--text-primary)]"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    )}
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <span className={cn(idx === safeIdx && "text-[var(--accent)]")}>
                        {item.icon}
                      </span>
                      <span className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                        {item.label}
                      </span>
                      <span className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)]">
                        {item.group}
                      </span>
                    </div>
                    {item.hint && (
                      <kbd className="max-w-[180px] shrink-0 truncate border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                        {item.hint}
                      </kbd>
                    )}
                  </button>
                ))
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
