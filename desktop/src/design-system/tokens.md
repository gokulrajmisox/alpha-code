# ALPHA CODE Design System Tokens

Authoritative CSS variables live in [`../styles/tokens.css`](../styles/tokens.css).

## Monochrome Surface Scale

- **Dark**: `#08090B` (canvas), `#101114` (sidebar), `#131519` (surface), `#17191E` (elevated), `#1C1F26` (composer).
- **Light**: `#FFFFFF` (canvas), `#F7F8FA` (surface), `#F0F1F3` (elevated).
- **Zero blue accents** across default, focus, active, and indicator states. Focus rings use high-contrast neutral outlines.

## Typography

- Primary UI: `Geist Sans` (bundled locally via `@fontsource/geist-sans`).
- Technical metadata / IDs / model strings: `Geist Mono` (bundled locally via `@fontsource/geist-mono`).

## Motion Tiers (`motion.ts`)

| Tier | Duration | Usage |
| --- | --- | --- |
| `micro` | `140ms` | Hover highlights, active toggles, icon swaps |
| `popover` | `190ms` | Model selector, orchestration popover, contextual menus |
| `panel` | `260ms` | Drawers, expandable stage panels, Vision companion |
| `major` | `360ms` | Route/view transitions |

All transitions fall back to `0ms` under `prefers-reduced-motion: reduce`.
