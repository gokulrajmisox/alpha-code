# ALPHA VISION Model Routing (`qwen3-vl:2b` + `qwen3.5:2b`)

## Dual-Model Responsibilities

| Role | Default Ollama Tag | Responsibility |
| --- | --- | --- |
| **Vision** | `qwen3-vl:2b` | Screenshot interpretation, visual grounding, GUI layout & error inspection, post-action visual verification |
| **Reasoning** | `qwen3.5:2b` | Intent interpretation, task planning, structured JSON next-action selection, recovery decisions, summarization |

## Official Ollama Endpoints Used

- `GET /api/version` — reachability and runtime version.
- `GET /api/tags` — real installed model discovery (never hardcoded).
- `GET /api/ps` — active loaded models, `size`, `size_vram`, `context_length`.
- `POST /api/chat` — official multimodal format (`images: [raw_base64_png]`, data-URL prefix stripped), NDJSON streaming (`stream: true`) and non-stream modes, `num_ctx`, `temperature`, `keep_alive`, timeout, cancellation.
- `POST /api/generate` — warmup/load (`prompt: ""`) and explicit unload (`keep_alive: 0`).

## Strict Local-Only Guarantees

- Stored at `<alpha_home>/desktop-local-vision.json`.
- `local_only_enforced: true` rejects any non-loopback endpoint.
- If Ollama or a required model is missing, the router returns an explicit error explaining that visual operations or reasoning are unavailable. **Never silently switches to a cloud API or transmits desktop screenshots externally.**
- Never automatically downloads heavyweight models.
