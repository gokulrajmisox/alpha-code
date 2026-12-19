# Model & Vision Providers

ALPHA CODE uses modular provider crates (`crates/alpha-provider-*`) with dynamic
catalog discovery and offline fallback arrays. For authentication details and
OAuth flows, see [../OAUTH.md](../OAUTH.md) and [PROVIDER_DOCTOR.md](PROVIDER_DOCTOR.md).

## LLM Provider Crates in Workspace

| Crate(s) | Provider Family |
| --- | --- |
| `alpha-provider-anthropic`, `alpha-provider-anthropic-runtime` | Anthropic Claude |
| `alpha-provider-openai`, `alpha-provider-openai-runtime` | OpenAI / Codex (SSE & WebSocket Responses API) |
| `alpha-provider-gemini`, `alpha-provider-gemini-runtime` | Google Gemini |
| `alpha-provider-bedrock` | AWS Bedrock (Cargo feature `bedrock`, enabled by default) |
| `alpha-provider-copilot`, `alpha-provider-copilot-runtime` | GitHub Copilot |
| `alpha-provider-openrouter`, `alpha-provider-openrouter-runtime` | OpenRouter & OpenAI-compatible profile endpoints |
| `alpha-provider-antigravity`, `alpha-provider-antigravity-runtime` | Antigravity provider runtime |
| `alpha-provider-cursor-runtime` | Cursor provider runtime |
| `alpha-provider-grok-build-runtime` | Grok-build provider runtime |
| `alpha-provider-core`, `alpha-provider-metadata`, `alpha-provider-env` | Shared traits, metadata catalog, environment resolution |
| `alpha-provider-doctor` | Diagnostic runner (`alpha provider-doctor`) |

Local and self-hosted backends (such as Ollama and LM Studio) connect through
OpenAI-compatible endpoint configuration or `alpha-vision`'s Ollama adapter.

## Model Discovery Contract

Per [../AGENTS.md](../AGENTS.md):

1. Static model arrays are **offline fallbacks**, never release allowlists.
2. Providers with a catalog API implement both **cached prefetch** and
   **explicit refresh** (bypassing fresh caches).
3. On network, authentication, or malformed-response errors, the **last-good
   cached catalog** is preserved.
4. Persistent caches are scoped to their endpoint URL.
5. Refresh fanout publishes `models_updated` to long-lived sessions, not only
   startup/login.

## Diagnostics Commands

```sh
# Offline diagnostic (no API key required, no spend)
alpha provider-doctor <provider> --tier offline

# Catalog check (uses key, minimal/no spend)
alpha provider-doctor <provider> --tier catalog --json

# End-to-end auth smoke test
alpha auth-test --all-configured --no-smoke

# Inspect live verification coverage ledger
alpha provider-test-coverage
```

## ALPHA VISION Providers (`crates/alpha-vision/src/providers.rs`)

`VisionModelRouter` builds multimodal payloads for:

- **Ollama** (supports `local_only = true` loopback enforcement via `is_loopback_url`)
- **Google Gemini Live** (WebSocket `wss://` payload formatting)
- **DeepSeek**
- **OpenAI-compatible endpoints**

Credentials are reused from existing `ALPHA_*` and standard environment
variables rather than duplicated into separate vision config files.
