import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Activity,
  Bot,
  Eye,
  FolderGit2,
  Home,
  Moon,
  Search,
  Settings,
  Sparkles,
  Sun,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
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

export function CommandPalette() {
  const {
    commandPaletteOpen,
    setCommandPaletteOpen,
    setRoute,
    openProject,
    projects,
    setOnboardingOpen,
    refreshAll,
  } = useAppStore();
  const { resolved, setMode } = useTheme();
  const reduced = useReducedMotion();
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (commandPaletteOpen) {
      setQuery("");
      setActiveIdx(0);
      window.setTimeout(() => inputRef.current?.focus(), 10);
    }
  }, [commandPaletteOpen]);

  const items = useMemo<PaletteItem[]>(() => {
    const base: PaletteItem[] = [
      { id: "nav-home", group: "Navigate", label: "Go to Home", hint: "G H", icon: Home, onSelect: () => setRoute("home") },
      { id: "nav-projects", group: "Navigate", label: "Go to Projects", hint: "G P", icon: FolderGit2, onSelect: () => setRoute("projects") },
      { id: "nav-agents", group: "Navigate", label: "Go to Agents", hint: "G A", icon: Bot, onSelect: () => setRoute("agents") },
      { id: "nav-vision", group: "Navigate", label: "Go to ALPHA VISION", hint: "G V", icon: Eye, onSelect: () => setRoute("vision") },
      { id: "nav-activity", group: "Navigate", label: "Go to Activity", hint: "G L", icon: Activity, onSelect: () => setRoute("activity") },
      { id: "nav-settings", group: "Navigate", label: "Go to Settings", hint: "G S", icon: Settings, onSelect: () => setRoute("settings") },
      {
        id: "act-theme",
        group: "Preferences",
        label: `Switch to ${resolved === "dark" ? "light" : "dark"} theme`,
        icon: resolved === "dark" ? Sun : Moon,
        onSelect: () => setMode(resolved === "dark" ? "light" : "dark"),
      },
      {
        id: "act-onboarding",
        group: "Help",
        label: "Open setup guide",
        icon: Sparkles,
        onSelect: () => setOnboardingOpen(true),
      },
      {
        id: "act-refresh",
        group: "System",
        label: "Refresh backend status",
        icon: Activity,
        onSelect: () => void refreshAll(),
      },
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
    return [...base, ...projItems];
  }, [projects, resolved, setMode, setRoute, openProject, setOnboardingOpen, refreshAll]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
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
            className="relative z-10 w-full max-w-lg overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border-strong)] bg-[var(--bg-surface)]"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <div className="flex items-center gap-2.5 border-b border-[var(--border)] px-3.5 py-2.5">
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
                    setActiveIdx((i) => Math.min(filtered.length - 1, i + 1));
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setActiveIdx((i) => Math.max(0, i - 1));
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    select(filtered[activeIdx]);
                  }
                }}
                placeholder="Type a command or search projects…"
                className="flex-1 bg-transparent text-[13.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
              />
              <Kbd>Esc</Kbd>
            </div>

            <div className="max-h-[340px] overflow-y-auto p-1.5">
              {filtered.length === 0 ? (
                <p className="px-3 py-8 text-center text-[13px] text-[var(--text-tertiary)]">
                  No matching commands.
                </p>
              ) : (
                filtered.map((item, idx) => {
                  const Icon = item.icon;
                  const active = idx === activeIdx;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onMouseEnter={() => setActiveIdx(idx)}
                      onClick={() => select(item)}
                      className={cn(
                        "flex w-full items-center justify-between gap-3 rounded-[var(--radius-sm)] px-3 py-2 text-left text-[13px] cursor-pointer transition-colors",
                        active
                          ? "bg-[var(--bg-active)] text-[var(--text-primary)]"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      <span className="flex items-center gap-2.5 min-w-0">
                        <Icon className={cn("h-4 w-4 shrink-0", active ? "text-[var(--accent)]" : "text-[var(--text-tertiary)]")} aria-hidden="true" />
                        <span className="truncate">{item.label}</span>
                      </span>
                      <span className="flex items-center gap-2 shrink-0">
                        <span className="text-[11px] text-[var(--text-tertiary)]">{item.group}</span>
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
