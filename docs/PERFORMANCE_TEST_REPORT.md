# ALPHA CODE Desktop — Performance & Resource Report

**Date:** 2026-12-19  
**Host Environment:** Microsoft Windows 11 Home Single Language (`10.0.26300`), `15.23 GiB` RAM (`15973788` KB reported by WMI), entry-level laptop class (RTX 2050 4 GB VRAM target).  
**Binary Tested:** `desktop/src-tauri/target/release/alpha-code-desktop.exe` (release optimized, `custom-protocol` embedded bundle, isolated `ALPHA_HOME` and `WEBVIEW2_USER_DATA_FOLDER`).

---

## 1. Measured Runtime Metrics

| Metric | Measured Value | Test Condition |
| --- | --- | --- |
| Cold startup → interactive UI (`header` + `textarea`) | **`810 ms`** | Spawned release binary, CDP polling every `150 ms` |
| Rust host process idle RSS (`WorkingSet64`) | **`38.4 MB`** | Immediately after Home interactive on Dark theme |
| Rust host process post-churn RSS (`WorkingSet64`) | **`57.2 MB`** | After 60-model discovery, streaming, cancellation, `AgentComposer` CRUD, Vision capture, and 20 rapid route switches (expected one-time image/DB/module page warm-up) |
| Real desktop screen capture (`1920×1080`, change-gated, forced) | **`165 ms`** | Single `vision_capture_gated("primary", true)` call |
| Frontend production build (`tsc -b && vite build`) | **`10.87 s`** | Vite `6.4.6`, 8176 modules |
| Rust unit test suite (`58` tests) | **`0.40 s`** | Debug profile |
| Rust release build | **`1m 41s`** | Incremental optimized release build |
| Console errors / unhandled JS exceptions | **`0 / 0`** | Across full `suite_studio_e2e.mjs` |
| Backend stderr bytes | **`0`** | Clean exit |

*Note: WebView2 renderer child process memory (`msedgewebview2.exe`) and GPU VRAM utilization were not individually sampled in this automated run (`NOT TESTED`); only the Rust host `WorkingSet64` was measured directly via `Get-Process`.*

---

## 2. Bundle Composition (Key Chunks)

- `index.js`: `347.75 kB` (`102.70 kB` gzip)
- `motion.js` (Framer Motion): `143.84 kB` (`47.94 kB` gzip)
- `HomePage.js` (includes `PromptComposer` + `ModelSelector` + `@tanstack/react-virtual`): `63.67 kB` (`16.98 kB` gzip)
- `SettingsPage.js`: `49.44 kB` (`13.86 kB` gzip)
- `AgentsPage.js` (includes `AgentComposer` + `AgentRelay` + `ContextMeter`): `37.07 kB` (`10.64 kB` gzip)
- `icons.js`: `35.06 kB` (`7.15 kB` gzip)
- `VisionPage.js` (includes `VisionModeSelector` + `AgentGate`): `28.41 kB` (`9.03 kB` gzip)
- `index.css`: `89.94 kB` (`38.03 kB` gzip)
- Bundled local fonts: Geist Sans (`400/500/600` woff2) + Geist Mono (`400/500` woff2) — zero external font network fetches.

---

## 3. Performance Engineering Improvements Applied

1. **Eliminated listener churn on every keystroke** in `PromptComposer.tsx` (fixed missing `useEffect` deps) and `FloatingCommandBar.tsx` (fixed global `keydown` re-binding).
2. **Virtualized `ModelSelector` list** via `@tanstack/react-virtual` (already installed, zero new deps) so 60–128+ live discovered model catalogs render only visible rows.
3. **Removed `backdrop-blur-sm`** from the floating header (`AppShell.tsx`) to reduce GPU compositor cost on entry-level laptops.
4. **Session-level discovery cache** inside `ModelSelector.tsx` prevents redundant `/models` HTTP fetches when reopening the selector (explicit **Sync** button refreshes on demand).
5. **Transform/opacity-only motion** across `ContextualPopover`, `ProviderSelector`, `VisionModeSelector`, `AgentComposer`, and `AppShell`, with zero Three.js/WebGL continuous render loops and zero infinite JS animation timers.
6. **Note on live provider latency:** Measured in `suite_live_providers_e2e.mjs` (Groq `openai/gpt-oss-120b` completed end-to-end in ~`1.3 s`; time-to-first-token is not separately surfaced by the current summary script — `NOT TESTED` as an isolated metric).
