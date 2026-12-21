import React, { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { ThemeMode } from "./types";

export interface PaletteTokens {
  bgCanvas: string;
  surface: string;
  surfaceMuted: string;
  textPrimary: string;
  textSecondary: string;
  accent: string;
  border: string;
  inverseSurface: string;
  inverseText: string;
  borderRadius: number;
  gridLines: boolean;
}

export interface PalettePreset {
  id: string;
  name: string;
  description: string;
  baseMode: "dark" | "light";
  tokens: PaletteTokens;
}

export const PALETTE_PRESETS: PalettePreset[] = [
  {
    id: "cobalt",
    name: "Cobalt",
    description: "Architectural stone grey (#E8E8E6), stark ink, and selective Swiss cobalt (#3D4FE0).",
    baseMode: "light",
    tokens: {
      bgCanvas: "#E8E8E6",
      surface: "#F5F5F3",
      surfaceMuted: "#DFDFDD",
      textPrimary: "#111111",
      textSecondary: "#626262",
      accent: "#3D4FE0",
      border: "#C9C9C7",
      inverseSurface: "#111111",
      inverseText: "#FFFFFF",
      borderRadius: 2,
      gridLines: true,
    },
  },
  {
    id: "monochrome",
    name: "Monochrome",
    description: "Pure black-and-stone Swiss editorial palette with zero chromatic accent.",
    baseMode: "light",
    tokens: {
      bgCanvas: "#E8E8E6",
      surface: "#F5F5F3",
      surfaceMuted: "#DCDCD9",
      textPrimary: "#111111",
      textSecondary: "#5A5A58",
      accent: "#111111",
      border: "#C4C4C1",
      inverseSurface: "#111111",
      inverseText: "#FFFFFF",
      borderRadius: 0,
      gridLines: true,
    },
  },
  {
    id: "graphite",
    name: "Graphite",
    description: "Dark architectural studio graphite with crisp chalk ink and cobalt highlights.",
    baseMode: "dark",
    tokens: {
      bgCanvas: "#141413",
      surface: "#1C1C1A",
      surfaceMuted: "#252522",
      textPrimary: "#F4F4F2",
      textSecondary: "#9E9E9A",
      accent: "#5D6EFF",
      border: "#32322F",
      inverseSurface: "#F4F4F2",
      inverseText: "#111111",
      borderRadius: 2,
      gridLines: true,
    },
  },
  {
    id: "warm-neutral",
    name: "Warm Neutral",
    description: "Archival warm paper tone with deep charcoal typography and cobalt accents.",
    baseMode: "light",
    tokens: {
      bgCanvas: "#EAE6DF",
      surface: "#F6F3EE",
      surfaceMuted: "#DFDAD0",
      textPrimary: "#161513",
      textSecondary: "#646058",
      accent: "#3D4FE0",
      border: "#CCC6BC",
      inverseSurface: "#161513",
      inverseText: "#FFFFFF",
      borderRadius: 2,
      gridLines: true,
    },
  },
];

const DEFAULT_LIGHT_PRESET = PALETTE_PRESETS[0]; // Cobalt
const DEFAULT_DARK_PRESET = PALETTE_PRESETS[2]; // Graphite
const THEME_STORAGE_KEY = "alpha-swiss-theme-v1";
const PALETTE_STORAGE_KEY = "alpha-swiss-palette-v1";

interface StoredPaletteState {
  presetId: string;
  custom: boolean;
  tokens: PaletteTokens;
}

interface ThemeContextValue {
  mode: ThemeMode;
  resolved: "dark" | "light";
  presetId: string;
  isCustomPalette: boolean;
  palette: PaletteTokens;
  presets: PalettePreset[];
  setMode: (mode: ThemeMode) => void;
  toggle: () => void;
  applyPreset: (presetId: string) => void;
  updatePalette: (patch: Partial<PaletteTokens>) => void;
  resetPalette: () => void;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length === 3) {
    return [
      parseInt(clean[0] + clean[0], 16) || 0,
      parseInt(clean[1] + clean[1], 16) || 0,
      parseInt(clean[2] + clean[2], 16) || 0,
    ];
  }
  if (clean.length === 6) {
    return [
      parseInt(clean.slice(0, 2), 16) || 0,
      parseInt(clean.slice(2, 4), 16) || 0,
      parseInt(clean.slice(4, 6), 16) || 0,
    ];
  }
  return [61, 79, 224];
}

function rgba(hex: string, alpha: number): string {
  const [r, g, b] = hexToRgb(hex);
  const a = Math.max(0, Math.min(1, alpha));
  return `rgba(${r}, ${g}, ${b}, ${a.toFixed(3)})`;
}

function relativeLuminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function darkenHex(hex: string, amount: number): string {
  const [r, g, b] = hexToRgb(hex);
  const f = Math.max(0, Math.min(1, 1 - amount));
  const toHex = (n: number) => Math.round(n * f).toString(16).padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

function loadStoredTheme(): ThemeMode {
  try {
    const v = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (v === "dark" || v === "light" || v === "system") return v;
  } catch {
    // ignore storage errors
  }
  return "light";
}

function loadStoredPalette(): StoredPaletteState {
  try {
    const raw = window.localStorage.getItem(PALETTE_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<StoredPaletteState>;
      const preset = PALETTE_PRESETS.find((p) => p.id === parsed.presetId) ?? DEFAULT_LIGHT_PRESET;
      const tokens: PaletteTokens = {
        ...preset.tokens,
        ...(parsed.tokens ?? {}),
      };
      return {
        presetId: preset.id,
        custom: Boolean(parsed.custom),
        tokens,
      };
    }
  } catch {
    // ignore storage errors
  }
  return {
    presetId: DEFAULT_LIGHT_PRESET.id,
    custom: false,
    tokens: { ...DEFAULT_LIGHT_PRESET.tokens },
  };
}

function applySwissCssVariables(tokens: PaletteTokens, resolved: "dark" | "light") {
  const root = document.documentElement;
  root.dataset.theme = resolved;
  root.dataset.gridLines = tokens.gridLines ? "on" : "off";
  root.style.colorScheme = resolved;

  const isDark = resolved === "dark";
  const accentInk = relativeLuminance(tokens.accent) > 0.45 ? "#111111" : "#FFFFFF";
  const accentHover = isDark ? tokens.accent : darkenHex(tokens.accent, 0.12);
  const rad = Math.max(0, Math.min(8, Math.round(tokens.borderRadius)));

  root.style.setProperty("--bg-canvas", tokens.bgCanvas);
  root.style.setProperty("--bg-primary", tokens.bgCanvas);
  root.style.setProperty("--bg-surface", tokens.surface);
  root.style.setProperty("--bg-elevated", tokens.surface);
  root.style.setProperty("--bg-muted", tokens.surfaceMuted);
  root.style.setProperty("--bg-hover", isDark ? "rgba(255, 255, 255, 0.06)" : "rgba(17, 17, 17, 0.05)");
  root.style.setProperty("--bg-active", isDark ? "rgba(255, 255, 255, 0.11)" : "rgba(17, 17, 17, 0.09)");

  // Map legacy surface variable names cleanly to flat solid Swiss surfaces
  root.style.setProperty("--glass-bg-rail", tokens.surface);
  root.style.setProperty("--glass-bg-card", tokens.surface);
  root.style.setProperty("--glass-bg-elevated", tokens.surfaceMuted);

  root.style.setProperty("--text-primary", tokens.textPrimary);
  root.style.setProperty("--text-secondary", tokens.textSecondary);
  root.style.setProperty("--text-muted", tokens.textSecondary);
  root.style.setProperty("--text-tertiary", rgba(tokens.textPrimary, 0.56));
  root.style.setProperty("--text-disabled", rgba(tokens.textPrimary, 0.36));

  root.style.setProperty("--accent", tokens.accent);
  root.style.setProperty("--accent-hover", accentHover);
  root.style.setProperty("--accent-secondary", tokens.accent);
  root.style.setProperty("--accent-ink", accentInk);
  root.style.setProperty("--accent-soft", rgba(tokens.accent, isDark ? 0.18 : 0.1));
  root.style.setProperty("--accent-border", rgba(tokens.accent, 0.55));

  root.style.setProperty("--inverse-surface", tokens.inverseSurface);
  root.style.setProperty("--inverse-text", tokens.inverseText);

  root.style.setProperty("--border-subtle", tokens.border);
  root.style.setProperty("--border-default", tokens.border);
  root.style.setProperty("--border-strong", isDark ? "#4A4A46" : "#9E9E9B");
  root.style.setProperty("--border-focus", tokens.accent);
  root.style.setProperty("--grid-line", rgba(tokens.textPrimary, isDark ? 0.09 : 0.09));

  root.style.setProperty("--radius-xs", `${Math.max(0, Math.min(2, rad))}px`);
  root.style.setProperty("--radius-sm", `${rad}px`);
  root.style.setProperty("--radius-md", `${rad}px`);
  root.style.setProperty("--radius-lg", `${Math.min(6, rad + 2)}px`);

  root.style.setProperty("--success", isDark ? "#34D399" : "#157A3D");
  root.style.setProperty("--warning", isDark ? "#F59E0B" : "#A65B00");
  root.style.setProperty("--error", isDark ? "#F87171" : "#C62828");
}

export function ThemeProvider({ children }: { children: React.ReactNode }) {
  const [mode, setModeState] = useState<ThemeMode>(loadStoredTheme);
  const [paletteState, setPaletteState] = useState<StoredPaletteState>(loadStoredPalette);
  const [systemDark, setSystemDark] = useState(() =>
    typeof window !== "undefined"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : false
  );

  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, []);

  const resolved: "dark" | "light" =
    paletteState.custom || paletteState.presetId
      ? relativeLuminance(paletteState.tokens.bgCanvas) < 0.35
        ? "dark"
        : "light"
      : mode === "system"
        ? systemDark
          ? "dark"
          : "light"
        : mode;

  useEffect(() => {
    applySwissCssVariables(paletteState.tokens, resolved);
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, mode);
      window.localStorage.setItem(PALETTE_STORAGE_KEY, JSON.stringify(paletteState));
    } catch {
      // ignore
    }
  }, [mode, paletteState, resolved]);

  const applyPreset = useCallback((presetId: string) => {
    const found = PALETTE_PRESETS.find((p) => p.id === presetId);
    if (!found) return;
    setModeState(found.baseMode);
    setPaletteState({
      presetId: found.id,
      custom: false,
      tokens: { ...found.tokens },
    });
  }, []);

  const updatePalette = useCallback((patch: Partial<PaletteTokens>) => {
    setPaletteState((prev) => ({
      ...prev,
      custom: true,
      tokens: { ...prev.tokens, ...patch },
    }));
  }, []);

  const resetPalette = useCallback(() => {
    setModeState(DEFAULT_LIGHT_PRESET.baseMode);
    setPaletteState({
      presetId: DEFAULT_LIGHT_PRESET.id,
      custom: false,
      tokens: { ...DEFAULT_LIGHT_PRESET.tokens },
    });
  }, []);

  const setMode = useCallback((next: ThemeMode) => {
    setModeState(next);
    const targetDark = next === "dark" || (next === "system" && systemDark);
    const preset = targetDark ? DEFAULT_DARK_PRESET : DEFAULT_LIGHT_PRESET;
    setPaletteState({
      presetId: preset.id,
      custom: false,
      tokens: { ...preset.tokens },
    });
  }, [systemDark]);

  const toggle = useCallback(() => {
    setMode(resolved === "dark" ? "light" : "dark");
  }, [resolved, setMode]);

  const value = useMemo<ThemeContextValue>(
    () => ({
      mode,
      resolved,
      presetId: paletteState.presetId,
      isCustomPalette: paletteState.custom,
      palette: paletteState.tokens,
      presets: PALETTE_PRESETS,
      setMode,
      toggle,
      applyPreset,
      updatePalette,
      resetPalette,
    }),
    [mode, resolved, paletteState, setMode, toggle, applyPreset, updatePalette, resetPalette]
  );

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeContextValue {
  const ctx = useContext(ThemeContext);
  if (!ctx) throw new Error("useTheme must be used inside ThemeProvider");
  return ctx;
}
