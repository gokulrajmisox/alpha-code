import React, { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";

export type WorkspaceMode =
  | "chat"
  | "swarm"
  | "workflow"
  | "vision"
  | "github"
  | "project";

export type RightPanelTab =
  | "files"
  | "code"
  | "diffs"
  | "preview"
  | "terminal"
  | "memory"
  | "timeline"
  | "agents"
  | "workflow"
  | "permissions"
  | "tools"
  | "logs";

export interface EditorSnippet {
  title: string;
  language: string;
  content: string;
}

export type DesktopSettingsTab = "appearance" | "models" | "credits" | "workspace" | "shortcuts";

export interface LayoutState {
  leftWidth: number;
  rightWidth: number;
  leftCollapsed: boolean;
  rightCollapsed: boolean;
  swappedSides: boolean;
  workspaceMode: WorkspaceMode;
  rightTab: RightPanelTab;
  arcadeEnabled: boolean;
  arcadeGame: "runner" | "shooter" | "racing";
}

interface LayoutContextValue extends LayoutState {
  settingsOpen: boolean;
  settingsTab: DesktopSettingsTab;
  visionDrawerOpen: boolean;
  arcadeManualOpen: boolean;
  activePreviewFile: string | null;
  activeDiffFile: string | null;
  activeSnippet: EditorSnippet | null;
  openFileInEditor: (relativePath: string) => void;
  openSnippetInEditor: (title: string, language: string, content: string) => void;
  clearActiveSnippet: () => void;
  openFileDiff: (relativePath: string) => void;
  setActivePreviewFile: (relativePath: string | null) => void;
  setActiveDiffFile: (relativePath: string | null) => void;
  setLeftWidth: (w: number) => void;
  setRightWidth: (w: number) => void;
  setLeftCollapsed: (v: boolean) => void;
  toggleLeftCollapsed: () => void;
  setRightCollapsed: (v: boolean) => void;
  toggleRightCollapsed: () => void;
  setSwappedSides: (v: boolean) => void;
  toggleSwappedSides: () => void;
  setWorkspaceMode: (mode: WorkspaceMode) => void;
  setRightTab: (tab: RightPanelTab) => void;
  openRightTab: (tab: RightPanelTab) => void;
  setArcadeEnabled: (enabled: boolean) => void;
  setArcadeGame: (game: "runner" | "shooter" | "racing") => void;
  setArcadeManualOpen: (open: boolean) => void;
  openSettings: (tab?: DesktopSettingsTab) => void;
  closeSettings: () => void;
  setSettingsTab: (tab: DesktopSettingsTab) => void;
  setVisionDrawerOpen: (open: boolean) => void;
  resetLayout: () => void;
}

const VALID_MODES: WorkspaceMode[] = [
  "chat",
  "swarm",
  "workflow",
  "vision",
  "github",
  "project",
];

const VALID_RIGHT_TABS: RightPanelTab[] = [
  "files",
  "code",
  "diffs",
  "preview",
  "terminal",
  "memory",
  "timeline",
  "agents",
  "workflow",
  "permissions",
  "tools",
  "logs",
];

const DEFAULT_LAYOUT: LayoutState = {
  leftWidth: 304,
  rightWidth: 420,
  leftCollapsed: false,
  rightCollapsed: true,
  swappedSides: false,
  workspaceMode: "chat",
  rightTab: "code",
  arcadeEnabled: false,
  arcadeGame: "runner",
};

const STORAGE_KEY = "alpha-desktop-layout-v5";

function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, Math.round(n)));
}

function loadLayout(): LayoutState {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_LAYOUT;
    const p = JSON.parse(raw) as Partial<LayoutState>;
    return {
      leftWidth:
        typeof p.leftWidth === "number" ? clamp(p.leftWidth, 210, 390) : DEFAULT_LAYOUT.leftWidth,
      rightWidth:
        typeof p.rightWidth === "number" ? clamp(p.rightWidth, 290, 560) : DEFAULT_LAYOUT.rightWidth,
      leftCollapsed: Boolean(p.leftCollapsed),
      rightCollapsed: Boolean(p.rightCollapsed),
      swappedSides: Boolean(p.swappedSides),
      workspaceMode: VALID_MODES.includes(p.workspaceMode as WorkspaceMode)
        ? (p.workspaceMode as WorkspaceMode)
        : DEFAULT_LAYOUT.workspaceMode,
      rightTab: VALID_RIGHT_TABS.includes(p.rightTab as RightPanelTab)
        ? (p.rightTab as RightPanelTab)
        : DEFAULT_LAYOUT.rightTab,
      arcadeEnabled:
        typeof p.arcadeEnabled === "boolean" ? p.arcadeEnabled : DEFAULT_LAYOUT.arcadeEnabled,
      arcadeGame:
        p.arcadeGame === "runner" || p.arcadeGame === "shooter" || p.arcadeGame === "racing"
          ? p.arcadeGame
          : DEFAULT_LAYOUT.arcadeGame,
    };
  } catch {
    return DEFAULT_LAYOUT;
  }
}

const LayoutContext = createContext<LayoutContextValue | null>(null);

export function LayoutProvider({ children }: { children: React.ReactNode }) {
  const [layout, setLayout] = useState<LayoutState>(loadLayout);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<DesktopSettingsTab>("appearance");
  const [arcadeManualOpen, setArcadeManualOpen] = useState(false);
  const [activePreviewFile, setActivePreviewFile] = useState<string | null>(null);
  const [activeDiffFile, setActiveDiffFile] = useState<string | null>(null);
  const [activeSnippet, setActiveSnippet] = useState<EditorSnippet | null>(null);

  const openFileInEditor = useCallback((relativePath: string) => {
    const clean = relativePath.trim().replace(/^[/\\]+/, "").replace(/\\/g, "/");
    if (!clean) return;
    setActiveSnippet(null);
    setActivePreviewFile(clean);
    setLayout((prev) => ({ ...prev, rightTab: "code", rightCollapsed: false }));
  }, []);

  const openSnippetInEditor = useCallback((title: string, language: string, content: string) => {
    setActiveSnippet({ title, language, content });
    setLayout((prev) => ({ ...prev, rightTab: "code", rightCollapsed: false }));
  }, []);

  const clearActiveSnippet = useCallback(() => {
    setActiveSnippet(null);
  }, []);

  const openFileDiff = useCallback((relativePath: string) => {
    const clean = relativePath.trim().replace(/^[/\\]+/, "").replace(/\\/g, "/");
    if (!clean) return;
    setActiveDiffFile(clean);
    setLayout((prev) => ({ ...prev, rightTab: "diffs", rightCollapsed: false }));
  }, []);

  useEffect(() => {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(layout));
    } catch {
      // ignore storage errors
    }
  }, [layout]);

  const setLeftWidth = useCallback((w: number) => {
    setLayout((prev) => ({ ...prev, leftWidth: clamp(w, 210, 390) }));
  }, []);

  const setRightWidth = useCallback((w: number) => {
    setLayout((prev) => ({ ...prev, rightWidth: clamp(w, 290, 560) }));
  }, []);

  const setLeftCollapsed = useCallback((v: boolean) => {
    setLayout((prev) => ({ ...prev, leftCollapsed: v }));
  }, []);

  const toggleLeftCollapsed = useCallback(() => {
    setLayout((prev) => ({ ...prev, leftCollapsed: !prev.leftCollapsed }));
  }, []);

  const setRightCollapsed = useCallback((v: boolean) => {
    setLayout((prev) => ({ ...prev, rightCollapsed: v }));
  }, []);

  const toggleRightCollapsed = useCallback(() => {
    setLayout((prev) => ({ ...prev, rightCollapsed: !prev.rightCollapsed }));
  }, []);

  const setSwappedSides = useCallback((v: boolean) => {
    setLayout((prev) => ({ ...prev, swappedSides: v }));
  }, []);

  const toggleSwappedSides = useCallback(() => {
    setLayout((prev) => ({ ...prev, swappedSides: !prev.swappedSides }));
  }, []);

  const setWorkspaceMode = useCallback((workspaceMode: WorkspaceMode) => {
    setLayout((prev) => ({ ...prev, workspaceMode }));
  }, []);

  const setRightTab = useCallback((tab: RightPanelTab) => {
    setLayout((prev) => ({ ...prev, rightTab: tab }));
  }, []);

  const openRightTab = useCallback((tab: RightPanelTab) => {
    setLayout((prev) => ({ ...prev, rightTab: tab, rightCollapsed: false }));
  }, []);

  const setArcadeEnabled = useCallback((enabled: boolean) => {
    setLayout((prev) => ({ ...prev, arcadeEnabled: enabled }));
  }, []);

  const setArcadeGame = useCallback((game: "runner" | "shooter" | "racing") => {
    setLayout((prev) => ({ ...prev, arcadeGame: game }));
  }, []);

  const openSettings = useCallback((tab?: DesktopSettingsTab) => {
    if (tab) setSettingsTab(tab);
    setSettingsOpen(true);
  }, []);

  const closeSettings = useCallback(() => setSettingsOpen(false), []);

  const setVisionDrawerOpen = useCallback((open: boolean) => {
    setLayout((prev) => ({
      ...prev,
      workspaceMode: open ? "vision" : prev.workspaceMode === "vision" ? "chat" : prev.workspaceMode,
    }));
  }, []);

  const resetLayout = useCallback(() => {
    setLayout(DEFAULT_LAYOUT);
  }, []);

  const visionDrawerOpen = layout.workspaceMode === "vision";

  const value = useMemo<LayoutContextValue>(
    () => ({
      ...layout,
      settingsOpen,
      settingsTab,
      visionDrawerOpen,
      arcadeManualOpen,
      activePreviewFile,
      activeDiffFile,
      activeSnippet,
      openFileInEditor,
      openSnippetInEditor,
      clearActiveSnippet,
      openFileDiff,
      setActivePreviewFile,
      setActiveDiffFile,
      setLeftWidth,
      setRightWidth,
      setLeftCollapsed,
      toggleLeftCollapsed,
      setRightCollapsed,
      toggleRightCollapsed,
      setSwappedSides,
      toggleSwappedSides,
      setWorkspaceMode,
      setRightTab,
      openRightTab,
      setArcadeEnabled,
      setArcadeGame,
      setArcadeManualOpen,
      openSettings,
      closeSettings,
      setSettingsTab,
      setVisionDrawerOpen,
      resetLayout,
    }),
    [
      layout,
      settingsOpen,
      settingsTab,
      visionDrawerOpen,
      arcadeManualOpen,
      activePreviewFile,
      activeDiffFile,
      activeSnippet,
      openFileInEditor,
      openSnippetInEditor,
      clearActiveSnippet,
      openFileDiff,
      setLeftWidth,
      setRightWidth,
      setLeftCollapsed,
      toggleLeftCollapsed,
      setRightCollapsed,
      toggleRightCollapsed,
      setSwappedSides,
      toggleSwappedSides,
      setWorkspaceMode,
      setRightTab,
      openRightTab,
      setArcadeEnabled,
      setArcadeGame,
      openSettings,
      closeSettings,
      setVisionDrawerOpen,
      resetLayout,
    ]
  );

  return <LayoutContext.Provider value={value}>{children}</LayoutContext.Provider>;
}

export function useLayout(): LayoutContextValue {
  const ctx = useContext(LayoutContext);
  if (!ctx) throw new Error("useLayout must be used inside LayoutProvider");
  return ctx;
}
