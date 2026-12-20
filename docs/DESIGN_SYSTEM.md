# ALPHA CODE Design System

**Scope:** Unified monochrome design system for ALPHA CODE Desktop (`Tauri 2 + Rust + React 19 + TypeScript + Vite + Tailwind CSS v4`).

## 1. Visual Language & Ecosystem Adaptation

ALPHA CODE adapts interaction patterns locally (zero bloated third-party runtime packages) from the target component ecosystems while keeping a strict monochrome engineering identity:

| Ecosystem | Role in ALPHA CODE |
| --- | --- |
| **shadcn/ui** | Clean structural containers, buttons, popovers, inputs, dividers |
| **Intent UI** | Keyboard-first focus handling, `role="listbox"` / `role="option"` / `role="switch"` / `aria-expanded` overlays |
| **ReUI** | Compact configuration grids, team presets, stage status headers |
| **Kibo UI** | Copyable monochrome `CodeBlock`, structured attachments & timeline |
| **Animate UI / unstill / Craftwork** | Restrained, interruptible `transform`/`opacity` transitions (`desktop/src/design-system/motion.ts`) |
| **21st.dev / Untitled UI** | Typographic hierarchy, restrained surface contrast, dense readable toolbars |

## 2. Folder Layout

- `desktop/src/design-system/` — `motion.ts`, `tokens.md`, `index.ts`
- `desktop/src/components/ui/` — base monochrome primitives
- `desktop/src/components/model-selector/` — upgraded searchable, virtualized `ModelSelector` with favorites, recents, capability tags, and `visionOnly` mode
- `desktop/src/components/orchestration/` — `OrchestrationPanel`, `OrchestrationActivityBar`
- `desktop/src/components/chat/` — `ChatHeader`, `ChatTimeline`, `CodeBlock`
- `desktop/src/components/vision/` — `JarvisCircle`, `JarvisPanel`, `AlphaVisionWorkspace`, `JarvisMarkdown`

## 3. Color & Typography

- Authoritative variables live in `desktop/src/styles/tokens.css`.
- **Dark:** `#08090B` canvas, `#101114` sidebar, `#131519` surface, `#17191E` elevated, `#1C1F26` composer.
- **Light:** `#FFFFFF` canvas, `#F7F8FA` surface, `#F0F1F3` elevated.
- **Zero blue accents** across default, focus, active, and indicator states.
- **Typography:** Local `@fontsource/geist-sans` and `@fontsource/geist-mono` (no external CDN).

## 4. Motion Tiers & Accessibility

| Tier | Duration | Usage |
| --- | --- | --- |
| `micro` | `140ms` | Hover highlights, active toggles, icon swaps |
| `popover` | `190ms` | Model selector, orchestration popover |
| `panel` | `260ms` | Expandable drawers, Vision companion |
| `major` | `360ms` | Major route/view transitions |

All transitions respect `prefers-reduced-motion: reduce` (`duration: 0`).
