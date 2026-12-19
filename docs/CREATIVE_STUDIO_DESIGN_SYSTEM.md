# ALPHA CODE — Creative Engineering Studio Design System

## 1. Visual Identity & Color System

Strictly monochromatic, architectural, high-contrast studio palette — zero blue accents, zero neon glow, zero heavy glassmorphism.

| Role | Dark Theme (`data-theme="dark"`) | Light Theme (`data-theme="light"`) |
| --- | --- | --- |
| App Background | `#08090B` | `#FFFFFF` |
| Sidebar / Rail | `#0E0F12` | `#F7F7F5` |
| Surface | `#111216` | `#F7F7F5` |
| Elevated Surface | `#181A1F` | `#EFEFED` |
| Composer / Floating Popover | `#14161B` | `#FAFAFA` |
| Primary Text / Active Accent | `#F4F4F2` (ink `#08090B`) | `#141416` (ink `#FFFFFF`) |
| Body Text | `#D8DADF` | `#2F3136` |
| Secondary Text | `#989DA6` | `#64676E` |
| Tertiary / Metadata Text | `#686D76` | `#979BA3` |
| Hairline Border | `#262930` / `#1A1D23` | `#E2E2DD` / `#EEEEEA` |

Restrained semantic dots/alerts only (`--success`, `--warning`, `--error`), never decorative colored headings. Verified `MATCH_COUNT=0` for `#648bff`, `electric blue`, and `backdrop-blur` across `desktop/src/`.

---

## 2. Typography

Locally bundled via `@fontsource/geist-sans` and `@fontsource/geist-mono` (zero CDN requests):
- **Display (`.type-display`):** `clamp(2.25rem, 3.3vw, 3rem)`, `-0.042em` tracking, weight `500`.
- **Page Heading (`.type-page`):** `clamp(1.625rem, 2.1vw, 2rem)`, `-0.032em` tracking, weight `500`.
- **Section Heading (`.type-section`):** `1.0625rem`, `-0.02em` tracking.
- **Eyebrow (`.type-eyebrow`):** Geist Mono `0.6875rem`, uppercase, `0.14em` tracking.
- **Technical Metadata (`.type-meta`):** Geist Mono `0.71875rem`, `tabular-nums`.

---

## 3. Motion Tokens (`desktop/src/components/studio/motionTokens.ts`)

| Token | Value | Usage |
| --- | --- | --- |
| `STUDIO_DURATION.micro` | `0.12s` | Hover metadata transitions |
| `STUDIO_DURATION.button` | `0.16s` | Buttons, mode copy swap |
| `STUDIO_DURATION.dropdown` | `0.21s` | Standard dropdowns |
| `STUDIO_DURATION.panel` | `0.26s` | Contextual panels |
| `STUDIO_DURATION.workspace` | `0.36s` | Major workspace transitions |
| `STUDIO_SPRING.snappy` | `stiffness: 520, damping: 38, mass: 0.7` | Product switcher pill |
| `STUDIO_SPRING.popover` | `stiffness: 460, damping: 36, mass: 0.75` | Anchor-origin popover expansion |
| `STUDIO_SPRING.indicator` | `stiffness: 560, damping: 42, mass: 0.65` | Provider rail & Vision mode slider |

Every transition uses GPU-friendly `transform` / `opacity` only and automatically degrades to `{ duration: 0 }` under `prefers-reduced-motion: reduce`.

---

## 4. Reusable Studio Components (`desktop/src/components/studio/`)

1. **`ContextualPopover`**: Anchor-aware portal popover computing `transformOrigin` from the trigger's screen rect, clamping within viewport boundaries, auto-flipping above/below, cycling arrow keys, and restoring focus on `Escape`.
2. **`ProviderSelector`**: Vertical monochrome provider rail with `layoutId` shared indicator, real readiness dots (`configured` / `local` / `key`), and live discovered model counts.
3. **`ModelSelector`**: Signature studio instrument pairing `ProviderSelector` with a `@tanstack/react-virtual` model list, natural multi-token search (`vision`, `tools`, `local`, provider/model IDs), session discovery cache + **Sync** button, persisted recent selections, hover/focus metadata strip (never fabricated), and full keyboard navigation.
4. **`VisionModeSelector`**: Horizontal 4-mode segmented control (`Guide`, `Dry Run`, `Act`, `Background`) with sliding monochrome pill and animated description/safety panel.
5. **`AgentComposer`**: Ordered multi-agent role blueprint builder persisted via `desktop-agent-profiles.json` (`list_agent_profiles` / `save_agent_profile` / `remove_agent_profile`) with role presets, provider/model assignment, tool permission toggles, temperature/retries, and `localStorage`-persisted flow arrangement & ordering.
