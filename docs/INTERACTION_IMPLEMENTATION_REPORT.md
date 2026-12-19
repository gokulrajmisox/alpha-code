# ALPHA CODE — Interaction Implementation Report

**Date:** 2026-12-19

## Summary of Studio Components & Wiring

| File | Purpose | Real Backend / State Source |
| --- | --- | --- |
| [motionTokens.ts](file:///D:/alpha-code-main/desktop/src/components/studio/motionTokens.ts) | Shared studio durations, easing, springs, reduced-motion helper | N/A (pure tokens) |
| [ContextualPopover.tsx](file:///D:/alpha-code-main/desktop/src/components/studio/ContextualPopover.tsx) | Portal spatial popover with dynamic `transformOrigin`, viewport clamping, Escape focus restore | Anchor ref geometry |
| [ProviderSelector.tsx](file:///D:/alpha-code-main/desktop/src/components/studio/ProviderSelector.tsx) | Vertical provider rail with `layoutId` active surface | `list_providers_registry` + `settings.providers` |
| [ModelSelector.tsx](file:///D:/alpha-code-main/desktop/src/components/studio/ModelSelector.tsx) | Signature virtualized model selector with search, recents, live `/models` sync, metadata strip | `list_providers_registry`, `discover_provider_models`, `localStorage` recents |
| [VisionModeSelector.tsx](file:///D:/alpha-code-main/desktop/src/components/studio/VisionModeSelector.tsx) | Horizontal 4-mode segmented selector with animated safety panel | `VisionPage` state → `vision_run_mode` |
| [AgentComposer.tsx](file:///D:/alpha-code-main/desktop/src/components/studio/AgentComposer.tsx) | Team Blueprint Builder (presets, reorder, tools, provider/model, temp, retries) | `list_agent_profiles`, `save_agent_profile`, `remove_agent_profile` |
| [PromptComposer.tsx](file:///D:/alpha-code-main/desktop/src/components/shell/PromptComposer.tsx) | Fixed listener-churn bug, reused `ContextualPopover` (-219 lines), integrated `ModelSelector`, passed `(model, providerId)` | `alphaIpc`, `alpha://voice-event`, `alpha://voice-ptt-triggered` |
| [HomePage.tsx](file:///D:/alpha-code-main/desktop/src/pages/HomePage.tsx) | Tracks `selectedProviderId` alongside `selectedModel` into `start_execution` | `alphaIpc.startExecution` |
| [AppShell.tsx](file:///D:/alpha-code-main/desktop/src/components/shell/AppShell.tsx) | Removed `backdrop-blur-sm`; added spring `layoutId` on `ALPHA CODE` / `ALPHA VISION` dual-brand switcher | `useAppStore` |
| [VisionPage.tsx](file:///D:/alpha-code-main/desktop/src/pages/VisionPage.tsx) | Fixed `type-page` heading, `<Select>` chevron, wired `VisionModeSelector`, added `Escape` on expanded modal | `vision_list_monitors`, `vision_capture_gated`, `vision_run_mode`, `vision_embedded_*` |
| [AgentsPage.tsx](file:///D:/alpha-code-main/desktop/src/pages/AgentsPage.tsx) | Integrated `AgentComposer` clearly separated from live daemon swarm sessions | `get_agents_snapshot`, `daemon_*`, `*_agent_profile` |
| [SettingsPage.tsx](file:///D:/alpha-code-main/desktop/src/pages/SettingsPage.tsx) | Removed stale `"electric blue"` copy; added filter input for 10+ discovered models | `discover_provider_models`, `save_settings` |
| [FloatingCommandBar.tsx](file:///D:/alpha-code-main/desktop/src/components/shell/FloatingCommandBar.tsx) | Fixed global `keydown` effect missing dep array | `voice_process_transcript`, `vision_run_mode`, `voice_interrupt_all` |

## Dependencies

- **Zero new npm dependencies added.** Reused existing `framer-motion` (`12.12.1`), `@tanstack/react-virtual` (`3.13.6`), `lucide-react` (`0.511.0`), Tailwind CSS v4, and bundled Geist Sans/Mono.
- **Zero Three.js/WebGL loops introduced** to keep Windows laptop GPU/VRAM usage minimal.
