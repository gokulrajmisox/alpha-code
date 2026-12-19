import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Activity,
  Bot,
  Database,
  Eye,
  FileCode2,
  FolderGit2,
  FolderPlus,
  Home,
  Layers,
  Moon,
  Plus,
  Search,
  Settings,
  Sparkles,
  Sun,
} from "lucide-react";
import { useAppStore, type SettingsSection } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { useTheme } from "../../lib/theme";
import { cn } from "../../lib/utils";
import { Kbd } from "../ui";

interface PaletteItem {
  id: string;
  group: string;
  label: string;
  hint?: string;
  icon: React.ComponentType<{ className?: string }>;
  onSelect: () => void;
}

const SETTINGS_LINKS: { id: SettingsSection; label: string }[] = [
  { id: "general", label: "Settings: General" },
  { id: "appearance", label: "Settings: Appearance" },
  { id: "providers", label: "Settings: Models & providers" },
  { id: "voice", label: "Settings: Voice & speech" },
  { id: "accounts", label: "Settings: Accounts" },
  { id: "mcp", label: "Settings: MCP integrations" },
  { id: "agents", label: "Settings: Agent limits" },
  { id: "permissions", label: "Settings: Desktop permissions" },
  { id: "privacy", label: "Settings: Privacy" },
  { id: "resources", label: "Settings: Resources" },
  { id: "advanced", label: "Settings: Advanced CLI" },
];

function highlightMatch(text: string, query: string): React.ReactNode {
  const q = query.trim();
  if (!q) return text;
  const idx = text.toLowerCase().indexOf(q.toLowerCase());
  if (idx === -1) return text;
  return (
    <>
      {text.slice(0, idx)}
      <mark className="bg-[var(--accent-soft)] text-[var(--text-primary)] rounded-[2px] px-[1px]">
        {text.slice(idx, idx + q.length)}
      </mark>
      {text.slice(idx + q.length)}
    </>
  );
}

export function CommandPalette() {
  const {
    commandPaletteOpen,
    setCommandPaletteOpen,
    setRoute,
    openProject,
    activeProjectId,
    projects,
    agents,
    setSelectedAgentId,
    openSettingsSection,
    requestProjectsModal,
    toggleCommandBar,
    setOnboardingOpen,
    refreshAll,
  } = useAppStore();
  const { resolved, setMode } = useTheme();
  const reduced = useReducedMotion();
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);
  const [workspaceFiles, setWorkspaceFiles] = useState<string[]>([]);
  const [loadingFiles, setLoadingFiles] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!commandPaletteOpen) return;
    setQuery("");
    setActiveIdx(0);
    window.setTimeout(() => inputRef.current?.focus(), 10);

    if (activeProjectId && isTauriRuntime()) {
      setLoadingFiles(true);
      alphaIpc
        .getWorkspaceSnapshot(activeProjectId)
        .then((snap) => {
          const names = [
            ...snap.git_files.map((g) => g.path),
            ...snap.top_entries.filter((e) => !e.is_dir).map((e) => e.name),
          ];
          setWorkspaceFiles(Array.from(new Set(names)).slice(0, 40));
        })
        .catch(() => setWorkspaceFiles([]))
        .finally(() => setLoadingFiles(false));
    } else {
      setWorkspaceFiles([]);
      setLoadingFiles(false);
    }
  }, [commandPaletteOpen, activeProjectId]);

  const items = useMemo<PaletteItem[]>(() => {
    const base: PaletteItem[] = [
      { id: "nav-home", group: "Navigate", label: "Go to Home", hint: "G H", icon: Home, onSelect: () => setRoute("home") },
      { id: "nav-projects", group: "Navigate", label: "Go to Projects", hint: "G P", icon: FolderGit2, onSelect: () => setRoute("projects") },
      { id: "nav-product", group: "Navigate", label: "Go to Product Engine", hint: "G O", icon: Layers, onSelect: () => setRoute("product") },
      { id: "nav-agents", group: "Navigate", label: "Go to Agents", hint: "G A", icon: Bot, onSelect: () => setRoute("agents") },
      { id: "nav-vision", group: "Navigate", label: "Go to Desktop (ALPHA VISION)", hint: "G D", icon: Eye, onSelect: () => setRoute("vision") },
      { id: "nav-memory", group: "Navigate", label: "Go to Memory", hint: "G M", icon: Database, onSelect: () => setRoute("memory") },
      { id: "nav-activity", group: "Navigate", label: "Go to Activity", hint: "G L", icon: Activity, onSelect: () => setRoute("activity") },
      { id: "nav-settings", group: "Navigate", label: "Go to Settings", hint: "G S", icon: Settings, onSelect: () => setRoute("settings") },
      { id: "act-cmdbar", group: "Desktop", label: "Toggle Floating Command Bar", hint: "Ctrl+Shift+Space", icon: Eye, onSelect: () => toggleCommandBar() },
      { id: "act-create", group: "Actions", label: "Create new workspace", icon: Plus, onSelect: () => requestProjectsModal("create") },
      { id: "act-import", group: "Actions", label: "Import local repository", icon: FolderPlus, onSelect: () => requestProjectsModal("import") },
      {
        id: "act-theme",
        group: "Preferences",
        label: `Switch to ${resolved === "dark" ? "light" : "dark"} theme`,
        icon: resolved === "dark" ? Sun : Moon,
        onSelect: () => setMode(resolved === "dark" ? "light" : "dark"),
      },
      { id: "act-onboarding", group: "Help", label: "Open setup guide", icon: Sparkles, onSelect: () => setOnboardingOpen(true) },
      { id: "act-refresh", group: "System", label: "Refresh backend status", icon: Activity, onSelect: () => void refreshAll() },
    ];

    const projItems: PaletteItem[] = projects
      .filter((p) => !p.archived)
      .slice(0, 12)
      .map((p) => ({
        id: `proj-${p.id}`,
        group: "Projects",
        label: p.name,
        hint: p.branch ?? undefined,
        icon: FolderGit2,
        onSelect: () => openProject(p.id),
      }));

    const agentItems: PaletteItem[] = (agents?.agents ?? []).slice(0, 12).map((a) => ({
      id: `agent-${a.id}`,
      group: "Agents",
      label: a.label,
      hint: a.status,
      icon: Bot,
      onSelect: () => {
        setSelectedAgentId(a.id);
        setRoute("agents");
      },
    }));

    const fileItems: PaletteItem[] = workspaceFiles.map((file) => ({
      id: `file-${file}`,
      group: "Files",
      label: file,
      icon: FileCode2,
      onSelect: () => {
        if (activeProjectId) openProject(activeProjectId);
      },
    }));

    const settingsItems: PaletteItem[] = SETTINGS_LINKS.map((s) => ({
      id: `set-${s.id}`,
      group: "Settings",
      label: s.label,
      icon: Settings,
      onSelect: () => openSettingsSection(s.id),
    }));

    return [...base, ...projItems, ...agentItems, ...fileItems, ...settingsItems];
  }, [
    projects,
    agents,
    workspaceFiles,
    activeProjectId,
    resolved,
    setMode,
    setRoute,
    openProject,
    setSelectedAgentId,
    openSettingsSection,
    requestProjectsModal,
    toggleCommandBar,
    setOnboardingOpen,
    refreshAll,
  ]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items.slice(0, 24);
    return items.filter(
      (it) =>
        it.label.toLowerCase().includes(q) ||
        it.group.toLowerCase().includes(q) ||
        it.hint?.toLowerCase().includes(q)
    );
  }, [items, query]);

  useEffect(() => {
    setActiveIdx(0);
  }, [query]);

  const select = (item: PaletteItem | undefined) => {
    if (!item) return;
    setCommandPaletteOpen(false);
    item.onSelect();
  };

  return (
    <AnimatePresence>
      {commandPaletteOpen && (
        <div
          className="fixed inset-0 z-50 flex items-start justify-center pt-[14vh] px-4"
          role="dialog"
          aria-modal="true"
          aria-label="Global command palette"
        >
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            transition={{ duration: 0.14 }}
            className="fixed inset-0 bg-[var(--bg-overlay)]"
            onClick={() => setCommandPaletteOpen(false)}
          />
          <motion.div
            initial={reduced ? false : { opacity: 0, scale: 0.97, y: -6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, scale: 0.98, y: -4 }}
            transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            className="relative z-10 w-full max-w-lg overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg-composer)]"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-3.5 py-2.5">
              <Search className="h-4 w-4 text-[var(--text-tertiary)]" aria-hidden="true" />
              <input
                ref={inputRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    setCommandPaletteOpen(false);
                  } else if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setActiveIdx((i) => Math.min(Math.max(filtered.length - 1, 0), i + 1));
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setActiveIdx((i) => Math.max(0, i - 1));
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    select(filtered[activeIdx]);
                  }
                }}
                placeholder="Search projects, files, agents, settings, or commands…"
                aria-label="Search commands"
                className="flex-1 bg-transparent text-[13.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
              />
              {loadingFiles && (
                <span className="font-mono text-[10px] text-[var(--text-tertiary)]">indexing…</span>
              )}
              <Kbd>Esc</Kbd>
            </div>

            <div className="max-h-[340px] overflow-y-auto p-1.5" role="listbox">
              {filtered.length === 0 ? (
                <p className="px-3 py-8 text-center text-[13px] text-[var(--text-tertiary)]">
                  No matches for “{query}”.
                </p>
              ) : (
                filtered.map((item, idx) => {
                  const Icon = item.icon;
                  const active = idx === activeIdx;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      role="option"
                      aria-selected={active}
                      onMouseEnter={() => setActiveIdx(idx)}
                      onClick={() => select(item)}
                      className={cn(
                        "flex w-full items-center justify-between gap-3 rounded-[var(--radius-sm)] px-3 py-2 text-left text-[13px] cursor-pointer transition-colors",
                        active
                          ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      <span className="flex items-center gap-2.5 min-w-0">
                        <Icon
                          className={cn(
                            "h-3.5 w-3.5 shrink-0",
                            active ? "text-[var(--accent)]" : "text-[var(--text-tertiary)]"
                          )}
                          aria-hidden="true"
                        />
                        <span className="truncate">{highlightMatch(item.label, query)}</span>
                      </span>
                      <span className="flex items-center gap-2 shrink-0">
                        <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{item.group}</span>
                        {item.hint && <Kbd>{item.hint}</Kbd>}
                      </span>
                    </button>
                  );
                })
              )}
            </div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
