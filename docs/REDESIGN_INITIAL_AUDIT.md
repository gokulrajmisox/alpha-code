# ALPHA CODE Redesign — Initial Repository Audit

## Stack & Current Structure

- **Shell & Backend:** Tauri 2 (`#![forbid(unsafe_code)]`), Rust (`desktop/src-tauri/src/`), SQLite v4 (`crates/alpha-memory`), `alpha-vision`, `alpha-sys` (`stable-x86_64-pc-windows-gnullvm`).
- **Frontend:** React 19, TypeScript 5.8, Vite 6.4, Tailwind CSS v4, `@fontsource/geist-sans`, `@fontsource/geist-mono`, `framer-motion` 12, `lucide-react`, `@tanstack/react-virtual`.
- **Current Design Tokens:** `desktop/src/styles/tokens.css` — already monochrome dark (`#08090B`..`#252931`, `#F4F4F2` accent) and light (`#FFFFFF`..`#E3E3DF`, `#141416` accent) with zero blue and bundled Geist Sans + Geist Mono.
- **Current UI Folders:** `components/{alpha-motion,brand,react-bits,settings,shell,studio,ui,vision}/`, `pages/{ActivityPage,AgentsPage,HomePage,MemoryPage,ProductPage,ProjectsPage,SettingsPage,VisionPage,WorkspacePage}.tsx`.

## Existing Backend Systems Reused (No Duplicates Created)

| Subsystem | Module | Status & Reuse Strategy |
|---|---|---|
| Provider Registry & Discovery | `provider_registry.rs` | Reuse directly — already supports all direct API providers, custom OpenAI-compatible endpoints, shadowed built-in dedup, capability metadata, and `/models` discovery |
| Secret Storage | `secret_store.rs` | Reuse directly — OS keyring (write-only), zero secret exposure to React |
| Execution Engine & DAG | `execution_harness.rs`, `execution_types.rs` | Upgrade `build_default_multi_agent_nodes` + `run_multi_agent_dag` to accept real Orchestrator Model, `assignment_mode`, `disabled_agent_ids`, and worker-specific models |
| Agent Profiles | `agent_profiles.rs` | Reuse directly — persists `desktop-agent-profiles.json` with `provider`, `model`, `api_key_ref`, budgets, tools, and retries |
| Conversations & Persistence | `crates/alpha-memory/src/conversations.rs` | Reuse directly — SQLite v4 `conversations` and `conversation_messages` |
| ALPHA VISION & Jarvis | `jarvis_session.rs`, `vision_bridge.rs`, `voice_engine.rs` | Extend `JarvisPrefs` / `JarvisSnapshot` with independent `vision_provider_id`, `vision_model_id`, `reasoning_provider_id`, `reasoning_model_id` |
| OpenCode ACP (External) | `opencode_acp.rs` | Keep isolated as optional OpenCode-managed inference (`opencode-acp`), separate from direct API providers |

## Gaps Identified Before Redesign

1. **No configurable Orchestrator Model:** `build_default_multi_agent_nodes` previously hardcoded `["planner", "coder", "reviewer"]`, fell back silently to `ollama`/first configured provider, and had no orchestrator planning/synthesis nodes or `disabled_agent_ids`.
2. **No orchestration popover inside Chat composer:** users could not choose Orchestrator model, assignment mode (`single` / `per_agent` / `auto`), preset, or edit worker models directly from chat.
3. **No independent ALPHA VISION model selection:** `jarvis_session.rs` reused the chat `provider_id`/`model_id` or picked the first vision-capable provider. Vision needs strictly isolated persisted settings and a vision-only selector filtering out text-only models.
4. **Model selector lacked favorites & backend-persisted recents:** `ModelSelector.tsx` stored recents in `localStorage` only, without favorites or a vision-only filter mode.
5. **Design-system organization:** reusable primitives should live cleanly under `src/design-system/`, `src/components/{ui,chat,orchestration,model-selector,vision}/` using adapted patterns from shadcn/ui, Intent UI, ReUI, Kibo UI, Animate UI, 21st.dev, Craftwork, unstill, and Untitled UI without installing bloated duplicate runtimes.

## Component Ecosystem Strategy (Zero Blind Dependency Bloat)

Rather than bundling conflicting UI runtimes into `package.json`, we adapt minimal, zero-bloat monochrome React 19 + Tailwind v4 components locally using our existing `framer-motion`, `lucide-react`, `@tanstack/react-virtual`, and `tokens.css`:
- **shadcn/ui patterns:** buttons, dialogs, popovers, inputs, selects, badges, accessible focus states.
- **Intent UI / React Aria patterns:** roving keyboard navigation, `aria-selected`, Escape-to-close, focus restoration.
- **ReUI patterns:** structured orchestration timeline rows, capability filters, metadata strips.
- **Kibo UI patterns:** syntax-formatted code blocks with copy button, attachment chips/dropzone.
- **Animate UI / Craftwork / unstill patterns:** transform/opacity-only motion presets (`100–180ms` micro, `160–240ms` popover, `220–320ms` panel) respecting `prefers-reduced-motion`.
- **Untitled UI / 21st.dev patterns:** crisp spacing scale, clean monochrome contrast, disciplined visual hierarchy.
