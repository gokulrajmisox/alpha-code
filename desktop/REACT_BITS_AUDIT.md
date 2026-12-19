# ALPHA CODE Desktop — React Bits Integration Audit & Remediation Log

**Original Audit Date:** 2026-12-19  
**Remediation Verified:** 2026-12-19 (branch `feat/art-direction-reset`, uncommitted)  
**Scope:** All 10 requested React Bits components across all 7 pages plus the 6 Chromium QA bugs discovered during Art Direction verification.

> **Excluded by explicit decision (unchanged):** `FolderFloat` (`matter-js`), `GooeyNav` (WebGL2 SDF shader), and `GlassIcons` (truncated upstream paste + WebGL2 / Chromium-only SVG `backdrop-filter`).

---

## Final Status Matrix

| Component | Source Exists | Imported | Rendered | Real Data | Interactions | Theme Support | Reduced Motion | Final Status |
|---|---|---|---|---|---|---|---|---|
| **AgentGate** | Yes | `VisionPage.tsx:13` | `VisionPage.tsx:167` (`vision?.pending_approval`) | Yes (`vision.pending_approval`) | Fixed (`disabled={busy}`, controlled `decision={null}` so failed IPC never settles) | Fixed (monochrome SVG fills, unified `--ag-bg`) | Yes (`useReducedMotion()` + CSS `@media (prefers-reduced-motion: reduce)`) | **FULLY INTEGRATED** *(live approval trigger requires running `alpha vision ui`)* |
| **AgentRelay** | Yes | `AgentsPage.tsx:17` | `AgentsPage.tsx:237` (`advanced && list.length > 0`) | Yes (real `agents` list; honest note that peer message edges are not exposed by backend) | Yes (`onChange={setSelectedId}`, arrow/Home/End keys, honest empty state) | Yes (monochrome text, `#648BFF` active wire/mark) | Fixed (`useReducedMotion()` + `matchMedia` + CSS reduce rule) | **FULLY INTEGRATED (scoped to routing selection)** *(no peer message-edge stream in `AgentsSnapshot`)* |
| **ContextMeter** | Yes | `AgentsPage.tsx:17` | `AgentsPage.tsx:381` (`tokenItems.length > 0`) | Yes (non-null `context_tokens` / `output_tokens` vs `swarm_default_token_budget`) | Yes (expand/collapse, hover/focus/pin rows, `Escape` closes) | Fixed (`--cm-bg` unified in `ContextMeter.css`) | Yes (`useReducedMotion()`) | **FULLY INTEGRATED** *(live render requires `~/.alpha/state/swarm/*.json`)* |
| **KeyReveal** | Yes | `SettingsPage.tsx:17` | `SettingsPage.tsx:290` (`apiKeyDraft.trim().length > 0`) | Yes (unsaved local draft only; never reads stored keys) | Yes (`mode="hold"`, `copyable={false}`, auto-hide 4s, `Escape`/blur/visibility hides) | Yes (Dark & Light live-verified with `rb_test_12345678`) | Yes (`useReducedMotion()`) | **FULLY INTEGRATED** *(live-verified)* |
| **LatticeLoader** | Yes | `HomePage.tsx:5`, `VisionPage.tsx:13`, `WorkspacePage.tsx:19` | `HomePage.tsx:214`, `VisionPage.tsx:93`, `WorkspacePage.tsx:494` | Yes (`submitting \|\| runningAgents.length > 0`, `isCapturing`, `testing \|\| testResult`) | Read-only live status + timer + `role="status"` announcements | Yes (monochrome text/timer, `#648BFF` dots) | Yes (CSS `@media (prefers-reduced-motion: reduce)`) | **FULLY INTEGRATED** *(active states require live Tauri task/capture/test)* |
| **SwipeRow** | Yes | `SettingsPage.tsx:17` | `SettingsPage.tsx:340` (`settings?.mcp_servers`) | Yes (`m.name`, `alphaIpc.removeMcpServer`) | Fixed (`removingMcpName` disabled guard, Promise-rejection rollback restores row on failed IPC) | Fixed (TSX defaults switched to `var(--error)` / `var(--bg-active)` + `--error-ink` for AA contrast) | Fixed (`useReducedMotion()`, instant `0ms` collapse, CSS reduce rule) | **FULLY INTEGRATED** *(live remove requires `~/.alpha/mcp.json` entry inside Tauri)* |
| **FuseButton** | Yes | `WorkspacePage.tsx:19` | `WorkspacePage.tsx:179` (active project header) | Yes (`project.id`, `project.archived`, `alphaIpc.updateProjectFlags`) | Fixed (`archiving` disabled guard + `committedRef` prevents duplicate commits; 4s undo + `Escape`) | Yes (monochrome label, `#648BFF` countdown ring) | Fixed (`useReducedMotion()` uses static `setTimeout` instead of Web Animations API sweep) | **FULLY INTEGRATED** *(live archive requires open project inside Tauri)* |
| **FolderFloat** | No | No | No | No | No | N/A | N/A | **NOT INTEGRATED** *(excluded — avoids `matter-js`)* |
| **GooeyNav** | No | No | No | No | No | N/A | N/A | **NOT INTEGRATED** *(excluded — avoids WebGL2)* |
| **GlassIcons** | No | No | No | No | No | N/A | N/A | **BLOCKED** *(truncated upstream source + WebGL2)* |

---

## Remediation Log

### Phase 1 — React Bits Audit Fixes

| Component | Original Issue | Fix Implemented | Files Modified |
|---|---|---|---|
| **AgentGate** | Missing `disabled` prop; uncontrolled settle on failed IPC; hardcoded `#ffefc9` / `white` / `#cbcbd0` / `#000` / `#090A0C`; unused `--ag-bg` override; missing CSS reduced-motion rule. | Added `disabled` prop + `aria-busy` + `data-disabled`; passed controlled `decision={null}` and `disabled={busy}` from `VisionPage.tsx` so failed `visionConfirm` keeps the prompt unsettled; replaced SVG fills/strokes with monochrome design tokens (`var(--bg-active)`, `var(--text-primary)`, `var(--text-tertiary)`); used `var(--ag-bg)` directly; added `@media (prefers-reduced-motion: reduce)`. | `desktop/src/components/react-bits/AgentGate.tsx`, `desktop/src/components/react-bits/AgentGate.css`, `desktop/src/pages/VisionPage.tsx` |
| **AgentRelay** | Backend does not expose peer inter-agent message edges; returned `null` on empty array; only checked `matchMedia` once without React `useReducedMotion()`. | Verified `desktop/src-tauri/src/lib.rs:955-1037` (`get_agents_snapshot` only reads `members` and `/plan/items`, no message edges exist). Preserved real selection without fabricating edges; added honest caption in `AgentsPage.tsx` and honest empty message in `AgentRelay.tsx`; added `useReducedMotion()` + CSS reduced-motion rule. | `desktop/src/components/react-bits/AgentRelay.tsx`, `desktop/src/components/react-bits/AgentRelay.css`, `desktop/src/pages/AgentsPage.tsx` |
| **ContextMeter** | `ContextMeter.css` bypassed `--cm-bg`. | Switched panel background to `var(--cm-bg)` to match prop contract. | `desktop/src/components/react-bits/ContextMeter.css` |
| **SwipeRow** | Hardcoded TSX defaults (`#D64C4C`, `#30343B`) overrode CSS tokens; no in-flight disabled guard; async IPC failure left row collapsed. | Added `--error-ink` token (`#08090B` dark / `#FFFFFF` light) for AA contrast; switched TSX defaults to `var(--error)` / `var(--bg-active)`; handled CSS vars in `--sr-on-action` / `--sr-on-drawer`; made `onCommit` Promise-aware with rollback (`setPhase("idle")`, `x.set(0)`) on rejection; added `removingMcpName` guard in `SettingsPage.tsx`; added instant `0ms` reduced-motion collapse + CSS reduce rule. | `desktop/src/styles/tokens.css`, `desktop/src/components/react-bits/SwipeRow.tsx`, `desktop/src/components/react-bits/SwipeRow.css`, `desktop/src/pages/SettingsPage.tsx` |
| **FuseButton** | JS `el.animate(...)` ran even under reduced motion; lacked explicit double-commit guard & host `disabled={archiving}`. | Imported `useReducedMotion()`; uses static `window.setTimeout` fallback (preserving exact 4s undo + `Escape`) when reduced motion is active; added `committedRef` inside `FuseButton.tsx` and `archiving` guard in `WorkspacePage.tsx`. | `desktop/src/components/react-bits/FuseButton.tsx`, `desktop/src/pages/WorkspacePage.tsx` |

### Phase 2 — Six Chromium QA Bug Fixes

| # | Bug | Root Cause | Fix Implemented | Files Modified |
|---|---|---|---|---|
| 1 | Select chevron overlapped first letter of `No workspace`, `Default model`, `Assist`. | Tailwind v4 `bg-[right_0.5rem_center] bg-[length:11px_11px]` failed to pair reliably with inline `style.backgroundImage`. | Moved `backgroundRepeat`, `backgroundPosition: "right 0.55rem center"`, and `backgroundSize: "11px 11px"` into `style` and kept `pr-7`. | `desktop/src/components/ui/index.tsx` |
| 2 | `Activity -> Settings` occasionally froze `<main>` on `Activity`. | `AnimatePresence mode="wait"` around lazy `<Suspense>` routes raced during chunk exit. | Replaced `AnimatePresence mode="wait"` with direct keyed `<motion.div key={route}>` mount entrance inside `<Suspense>`. | `desktop/src/App.tsx` |
| 3 | Home `Workspaces` row occluded by sticky bottom composer at `1280×720`. | Excessive vertical padding (`pt-12`/`mt-12`/`mt-10` + `pt-8 pb-6` composer dock). | Tightened vertical rhythm slightly (`pt-7`/`md:pt-9`/`mt-8`/`mt-7` + `pt-4 pb-4` composer dock) without changing visual design. | `desktop/src/pages/HomePage.tsx`, `desktop/src/components/shell/PromptComposer.tsx` |
| 4 | Double blue focus ring on composer `<textarea>`. | Global `:focus-visible` box-shadow applied inside the already-ringed composer `<form>`. | Added `.alpha-composer-input:focus-visible { box-shadow: none; }` while keeping single `#648BFF` `--shadow-composer-focus` on the outer form. | `desktop/src/index.css`, `desktop/src/components/shell/PromptComposer.tsx` |
| 5 | `Escape` did not close the `8x` Agent/Context popover. | No window-level `Escape` handler existed while `configOpen` was true. | Added `useEffect` `keydown` listener closing popover and restoring focus to `configButtonRef`. | `desktop/src/components/shell/PromptComposer.tsx` |
| 6 | Light-mode `API key` password input rendered darker than adjacent `<select>`. | Browser password/autofill UA styling shaded `input[type="password"]`. | Set explicit `backgroundColor: "var(--bg-input)"` on `<Input>` plus `input[type="password"]` and `:-webkit-autofill` rules matching `--bg-input` / `--text-primary`. | `desktop/src/components/ui/index.tsx`, `desktop/src/index.css` |

---

## Verification Evidence

- **`npm run typecheck` (`tsc --noEmit`):** **PASS** (exit `0`).
- **`npm run build` (`tsc -b && vite build`):** **PASS** (exit `0`, `9.59s`, local `Geist Sans` & `Geist Mono` bundled in `dist/assets/`).
- **Tauri Rust check (`cargo check --config "build.rustc-wrapper=''"`):** **PASS** (exit `0`, `1.41s`, 0 warnings).
- **Final Chromium QA (`http://127.0.0.1:1420/`):** **0 console errors / 0 uncaught page errors**.
  - All 6 bugs verified **PASS** (single right-side chevrons; `Activity -> Settings -> Home` transitions cleanly; `Workspaces` visible above composer at `1280×720` with `571.09px < 583.28px`, `1366×768` with `581.34px < 631.28px`, `1440×900` with `647.34px < 763.28px`; single outer `#648BFF` composer focus ring; `Escape` closes `8x` popover; Light `API key` input renders pure `#FFFFFF` with `KeyReveal` `rb_••••••••••5678`).
  - Core interactive popovers verified **PASS**: `Offline` diagnostics (`Retry`), `no provider` (`Manage`), sidebar `No workspace` switcher (`Create workspace` / `Import repository`), Home suggestion `04` Vision capability warning toast, `Ctrl+K` palette highlighting `Settings: Models & providers`.
  - All 7 pages (`Home`, `Projects`, `Workspace`, `Agents`, `Vision`, `Activity`, `Settings`) reported **0 horizontal overflow**.
  - Reduced-motion CSS rule confirmed present in compiled `/assets/index-CNqgegzK.css` (`page.emulateMedia` is unavailable in the browser sandbox).
  - Final clean Light `1280×720` screenshot captured at `final_step_217.png`.

---

## Remaining Honest Limitations

1. **Offline browser preview vs live Tauri backend:** `AgentGate`, `AgentRelay`, `ContextMeter`, `SwipeRow`, `FuseButton`, and active `LatticeLoader` states are fully wired and typechecked, but cannot be interactively triggered in standalone browser preview without real `~/.alpha/` swarm JSONs, MCP entries, a selected project, or a running `alpha vision ui` server inside Tauri.
2. **Inter-agent message edges:** `get_agents_snapshot` in `desktop/src-tauri/src/lib.rs` does not expose peer message edges, so `AgentRelay` intentionally displays real agent routing selection only (no fabricated edges).
3. **Live daemon agent control:** `control_agent` in `desktop/src-tauri/src/lib.rs` logs requests and returns `ok: false` with an honest notice directing users to `alpha` TUI/CLI.
4. **Automated JS unit/E2E tests:** No Vitest/Playwright suite is configured in `desktop/package.json` yet.
5. **Runtime `prefers-reduced-motion` emulation:** Verified statically in CSS and source code; browser sandbox does not expose `page.emulateMedia`.
