# ALPHA VISION Resource Management

Calibrated for **HP Victus fb3123AX (Ryzen 7 7445HS · RTX 2050 4 GB VRAM · 16 GB DDR5 RAM)**.

## Observed Host Baseline (2026-12-20)

- GPU: `NVIDIA GeForce RTX 2050`, `4096 MiB` total VRAM (`3962 MiB` free at idle).
- System RAM: probed dynamically at runtime via `sysinfo`.

## Memory & VRAM Discipline

| Control | Default | Behavior |
| --- | --- | --- |
| `dual_model_mode` | `false` | **Single-model loading** — automatically sends `POST /api/generate` (`keep_alive: 0`) to unload the idle sibling model before loading the requested model |
| `max_context_tokens` | `4096` | Passed as `options.num_ctx` (clamped `512..32768`) |
| `idle_unload_secs` | `180` | Sent via `keep_alive` and checked by `unload_idle_models()` |
| `max_image_width` | `1280` | Screenshot sizing limit before multimodal vision inference |
| `inference_timeout_secs` | `90` | Hard HTTP + streaming timeout |

- `dual_model_recommended` only evaluates `true` when free GPU VRAM `>= 3500 MiB` AND available system RAM `>= 6000 MiB`.
- Explicit **Unload** buttons appear in `Local models, automation & diagnostics` whenever Ollama reports loaded models in `/api/ps`.
- Out-of-memory responses are surfaced explicitly with recovery advice (no silent crash, no cloud fallback).
