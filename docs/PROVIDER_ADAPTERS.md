# ALPHA CODE — Provider Adapters Reference

## 1. Normalized `ProviderAdapter` Contract

Defined in `desktop/src-tauri/src/provider_adapter.rs`. All desktop harness executions share one normalized trait (`execute_turn`) returning:

- `text`: assembled response text (with incremental deltas pushed via `DeltaSink`).
- `tool_calls`: validated `ToolCallRequest` list (empty if unsupported or none emitted).
- `finish_reason`: normalized `FinishReason` (`Stop`, `ToolCalls`, `Length`, `ContentFilter`, `Incomplete`, `Error`).
- `usage`: `TokenUsageDelta` (`input_tokens`, `output_tokens`).

All adapters enforce:
- Per-request timeout (`tokio::select!` with `sleep` deadline).
- Immediate cancellation (`InterruptSignal::notified()` drops the HTTP response).
- Incremental chunk parsing via `reqwest::Response::chunk().await` (supports both SSE/NDJSON and `application/json` fallback).
- Mid-stream EOF detection (missing `[DONE]` / `finish_reason` / `done: true` yields `HarnessError::StreamDropped`).
- HTTP status classification: `429` (`RateLimited`, honors `Retry-After`), `500/502/503/504/529` (`TransientHttp`), `401/403` (`AuthFailed`, never retried), `400/413/422` (`ContextLengthExceeded` or `InvalidRequest`, never retried).
- Secret redaction on all error snippets.

## 2. Built-In Provider Registry

| ID | Protocol | Default Base URL | Credential Env / Keyring Ref | Streaming | Tool Calling |
|---|---|---|---|---|---|
| `openai` | `openai_compatible` / `openai_responses` | `https://api.openai.com/v1` | `OPENAI_API_KEY` | Yes | Yes |
| `anthropic` | `anthropic_messages` | `https://api.anthropic.com/v1` | `ANTHROPIC_API_KEY` | Yes | Yes |
| `gemini` | `gemini_native` | `https://generativelanguage.googleapis.com/v1beta` | `GEMINI_API_KEY` | Yes | Yes |
| `deepseek` | `openai_compatible` | `https://api.deepseek.com/v1` | `DEEPSEEK_API_KEY` | Yes | Yes |
| `mistral` | `openai_compatible` | `https://api.mistral.ai/v1` | `MISTRAL_API_KEY` | Yes | Yes |
| `openrouter` | `openai_compatible` | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` | Yes | Yes |
| `groq` | `openai_compatible` | `https://api.groq.com/openai/v1` | `GROQ_API_KEY` | Yes | Yes |
| `together` | `openai_compatible` | `https://api.together.xyz/v1` | `TOGETHER_API_KEY` | Yes | Yes |
| `fireworks` | `openai_compatible` | `https://api.fireworks.ai/inference/v1` | `FIREWORKS_API_KEY` | Yes | Yes |
| `huggingface` | `openai_compatible` | `https://router.huggingface.co/v1` | `HF_TOKEN` | Yes | Opt-in* |
| `zai` | `openai_compatible` | `https://api.z.ai/api/paas/v4` | `ZAI_API_KEY` | Yes | Yes |
| `nararouter` | `openai_compatible` | `https://api.nararouter.com/v1` (`NARAROUTER_BASE_URL` override) | `NARAROUTER_API_KEY` | Yes | Opt-in* |
| `ollama` | `ollama_native` | `http://127.0.0.1:11434` (`OLLAMA_HOST` override) | None (local) | Yes | No |
| `lm_studio` | `openai_compatible` | `http://127.0.0.1:1234/v1` (`LM_STUDIO_BASE_URL` override) | None (local) | Yes | No |
| Custom | `openai_compatible` (or native) | User-configured URL | Custom `env_var` in keyring | Configured | Configured |

\* Conservative capability defaults prevent assuming every OpenAI-compatible router or model supports tool calling or vision uniformly. Users can register custom model profiles with explicit capability flags in **Settings → Models & providers**.

## 3. Credential Resolution Order

1. Explicit process environment variable (if non-empty).
2. OS credential vault (`keyring` service `dev.alphacode.desktop`).
3. Read-only legacy fallback (`desktop-secrets.env`), never mutated or echoed.

## 4. Routing Policy

- Direct HTTP `ProviderAdapter` runs when the chosen provider has a resolved API key (or is an explicitly selected local endpoint).
- Supervised `alpha run --no-update` CLI fallback runs when no direct HTTP key was configured and a compiled `alpha` binary exists (preserving CLI OAuth sessions).
- Immediate `INITIALIZING` → `FAILED` occurs when neither is available.
