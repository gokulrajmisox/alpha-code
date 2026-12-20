# Redesign Implementation Report

**Branch:** `feat/opencode-acp`  
**Prior Audit:** [`docs/REDESIGN_INITIAL_AUDIT.md`](REDESIGN_INITIAL_AUDIT.md)

## Summary of Changes

### Rust Backend (`desktop/src-tauri/src/`)
- **`orchestration_config.rs`** *(new)*: Atomic BOM-safe persistence at `<alpha_home>/desktop-orchestration.json` for `OrchestrationConfig`, `AssignmentMode`, `RecentModelEntry`, `ConversationModelBinding`, `favorite_models`, and `build_orchestrated_multi_agent_nodes(...)` (real 3-stage DAG: `orchestrator-plan` → enabled workers → `orchestrator-synthesize`, no silent fallback).
- **`jarvis_session.rs`**: Added isolated `vision_provider_id`, `vision_model_id`, `reasoning_provider_id`, `reasoning_model_id` to `JarvisPrefs` / `JarvisSnapshot` with `set_vision_model` and `set_reasoning_model`.
- **`lib.rs`**:
  - Wired `mod orchestration_config;` and replaced `build_default_multi_agent_nodes` with `build_orchestrated_multi_agent_nodes`.
  - Recorded recents and per-conversation model bindings on single-turn and multi-agent dispatches.
  - Updated `jarvis_submit_input` (`vision_guide`) to resolve strictly from `j.snapshot().vision_provider_id`/`vision_model_id` (or first configured vision-capable provider when unset), never borrowing chat's model or silently falling back to text-only models.
  - Updated `jarvis_submit_input` (general reasoning) to prefer `reasoning_provider_id`/`reasoning_model_id` when explicitly set.
  - Registered IPC commands: `get_orchestration_config`, `save_orchestration_config`, `toggle_favorite_model`, `record_recent_model`, `set_conversation_model`, `jarvis_set_vision_model`, `jarvis_set_reasoning_model`.
- **`execution_harness.rs`**: Preserved `build_default_multi_agent_nodes` with `#[allow(dead_code)]`.

### Frontend (`desktop/src/`)
- **`lib/types.ts` & `lib/ipc.ts`**: Added orchestration config, favorite/recent, conversation binding, and Jarvis Vision/Reasoning model types & typed IPC wrappers.
- **`design-system/`** *(new)*: `motion.ts` (`micro` 140ms / `popover` 190ms / `panel` 260ms / `major` 360ms, reduced-motion safe), `tokens.md`, `index.ts`.
- **`components/model-selector/`** *(new)*: Upgraded `ModelSelector` with backend-persisted favorites & recents, verified `local`/`free`/`paid` tags, capability tags, `visionOnly` filter, `persistGlobalHistory` isolation flag, responsive provider rail, and keyboard nav. Re-exported from `components/studio/ModelSelector.tsx` for backward compatibility.
- **`components/orchestration/`** *(new)*: `OrchestrationPanel` (orchestrator model picker, team presets, assignment modes, per-agent worker model editors via `saveAgentProfile`, enable/disable toggles, live Stop shortcut) and `OrchestrationActivityBar`.
- **`components/chat/`** *(new)*: `ChatHeader`, `ChatTimeline`, and `CodeBlock`.
- **`components/shell/PromptComposer.tsx` & `pages/HomePage.tsx`**: Added **Orch** trigger + popover in composer toolbar, `ChatHeader`, `OrchestrationActivityBar`, `ChatTimeline`, `multi_agent` dispatch, and per-conversation model binding restoration on switch.
- **`components/vision/JarvisPanel.tsx` & `AlphaVisionWorkspace.tsx`**: Added independent Vision model selectors (`visionOnly={true}`, `persistGlobalHistory={false}`) wired strictly to `jarvisSetVisionModel`.

## Documentation Produced
- [`docs/REDESIGN_INITIAL_AUDIT.md`](REDESIGN_INITIAL_AUDIT.md)
- [`docs/DESIGN_SYSTEM.md`](DESIGN_SYSTEM.md)
- [`docs/CHAT_ORCHESTRATION_MODEL.md`](CHAT_ORCHESTRATION_MODEL.md)
- [`docs/AGENT_MODEL_ASSIGNMENT.md`](AGENT_MODEL_ASSIGNMENT.md)
- [`docs/ALPHA_VISION_MODEL_SELECTION.md`](ALPHA_VISION_MODEL_SELECTION.md)
- [`docs/PROVIDER_MODEL_CAPABILITIES.md`](PROVIDER_MODEL_CAPABILITIES.md)
- [`docs/REDESIGN_TEST_REPORT.md`](REDESIGN_TEST_REPORT.md) *(populated after live E2E execution)*
