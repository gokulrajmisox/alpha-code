# ALPHA VISION Model Selection

ALPHA VISION keeps its model selection **strictly isolated** from Chat and Multi-Agent Orchestration.

## 1. Storage Isolation

- **Chat & Orchestration:** `<alpha_home>/desktop-orchestration.json`
- **ALPHA VISION (Jarvis):** `<alpha_home>/desktop-jarvis.json` (`vision_provider_id`, `vision_model_id`, optional `reasoning_provider_id`, `reasoning_model_id`)

Changing the Vision model in `JarvisPanel` or `#/vision` never updates `desktop-orchestration.json`, global chat recents, or the chat composer's active model (`persistGlobalHistory={false}`). Changing the chat or orchestrator model never overwrites `vision_provider_id` / `vision_model_id`.

## 2. Vision-Only Filtering & Backend Guardrails

- Both `JarvisPanel` and `AlphaVisionWorkspace` open `<ModelSelector visionOnly={true} persistGlobalHistory={false} />`.
- Filtering matches the Rust backend check `vision_bridge::check_vision_model_support(entry, model_id)`:
  - Provider declares `capabilities.vision === true`, OR
  - Model ID matches known multimodal hints (`gpt-4o`, `gpt-5`, `claude-3`, `claude-4`, `gemini`, `qwen-vl`, `qwen2.5-vl`, `llava`, `pixtral`, `vision`, `vl-`, `-vl`).
- Manual entry of a text-only model ID while `visionOnly={true}` is rejected with an inline explanation.
- Inside `jarvis_submit_input` (`vision_guide` branch in `lib.rs`):
  1. Checks `j.snapshot().vision_provider_id` and `vision_model_id` **first** (never borrows chat's `input.provider_id`/`input.model_id`).
  2. If unset, selects the first configured/local provider that declares `capabilities.vision`.
  3. If the explicitly chosen Vision provider/model is unreachable or lacks vision support, returns an honest guidance message asking the user to pick a vision-capable model in ALPHA VISION.

## 3. IPC Commands

- `jarvis_set_vision_model(provider_id, model_id)`
- `jarvis_set_reasoning_model(provider_id, model_id)`
