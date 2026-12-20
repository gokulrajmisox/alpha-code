# Provider & Model Capabilities

ALPHA CODE displays only **verified** provider and model capability metadata returned from `provider_registry.rs` and live `/models` discovery (`discover_provider_models`).

## Capability Fields

| Field | Source | Display Behavior |
| --- | --- | --- |
| `context_length` | Discovered `/models` or registry `capabilities.context_window` | Displayed as e.g. `128k`, `1M` only when `> 0` |
| `supports_vision` | Discovered `/models` or registry `capabilities.vision` | Displayed as `vision`; also drives `visionOnly` filter alongside `check_vision_model_support` hints |
| `supports_tools` | Discovered `/models` or registry `capabilities.tool_calling` | Displayed as `tools` when true |
| `supports_streaming` | Discovered `/models` or registry `capabilities.streaming` | Displayed as `stream` when true |
| `pricing_input_per_m` / `pricing_output_per_m` | Discovered `/models` metadata | Displays `free` **only** when both input & output are explicitly `0`; `paid` **only** when input `> 0`; `local` for local endpoints (e.g. Ollama / LM Studio). Otherwise omitted. |

## Strict Rules

- Never fabricate model IDs, context windows, or pricing tags.
- Never share a selected model ID across different providers.
- Manual exact model IDs added via **Use ID** persist per provider in `manual_models` and are clearly tagged `manual`.
- Favorites (`favorite_models`) and recents (`recent_models`) persist atomically in `<alpha_home>/desktop-orchestration.json`.
