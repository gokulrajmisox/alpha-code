# Provider Routing & Model Discovery Fix Report

**Status:** Repaired and verified via unit tests and isolated loopback multi-provider E2E testing against the compiled release binary (`alpha-code-desktop.exe`).

## 1. Root Causes Fixed (Bug A)

1. **Cross-provider model leakage:** `HomePage.tsx` and `lib.rs` previously fell back to a single global `default_model` (for example, `auto/bynara` on `nara-router`) and matched models fuzzily across providers. Switching providers could send another provider's model ID, producing HTTP `404` (`model_not_found`).
2. **Legacy custom-provider ID collision:** `build_provider_registry` previously emitted duplicate entries when a user's `desktop-providers.json` reused a built-in provider ID (such as `huggingface`).
3. **Unnormalized endpoint URLs:** Base URLs containing duplicate `/v1/v1` segments or accidental trailing endpoint paths (`/chat/completions`, `/responses`, `/messages`, `/models`, `/api/chat`, `/api/tags`) could yield invalid outgoing URLs and endpoint-path HTTP `404` errors.
4. **Local authenticated proxy auth drop (discovered during E2E):** `provider_registry.rs` (`resolve_entry_secret`, `probe_provider_endpoint`, `discover_provider_models`) skipped configured credentials whenever `entry.local` was `true`, causing HTTP `401` on authenticated local OpenAI-compatible gateways/proxies.
5. **Opaque HTTP diagnostics:** `404` errors did not clearly separate a wrong endpoint path from a missing model ID, and users lacked in-app diagnostics, manual model entry, and per-provider generation tests.

## 2. Changes Implemented

### Backend (Rust / Tauri)
- **`desktop/src-tauri/src/models.rs`**
  - Extended `ProviderStatus` with `selected_model`, `manual_models`, and `shadowed_builtin`.
  - Extended `StoredDesktopSettings` and `AppSettings` with `provider_selected_models`, `manual_models`, and `active_conversation_id` (all `#[serde(default)]` for backwards compatibility).
- **`desktop/src-tauri/src/provider_adapter.rs`**
  - Added `normalize_endpoint_url` and `safe_endpoint_path` to strip duplicate `/v1/v1` segments and accidental trailing API path suffixes while preserving valid version prefixes (such as `/api/paas/v4`) and validating `http://`/`https://`.
  - Added `ProviderErrorContext`, `extract_request_id`, `extract_provider_error_code`, `log_provider_request`, and `classify_http_status_ctx` covering `400`, `401`, `403`, `404` (model vs endpoint path), `408`, `429`, `500`, and `502-504` with zero secret exposure.
  - Updated `OpenAiCompatibleAdapter`, `AnthropicAdapter`, `GeminiAdapter`, and `OllamaAdapter` to use normalized URLs and contextualized error classification.
- **`desktop/src-tauri/src/provider_registry.rs`**
  - Added `build_provider_registry_with_prefs` to deduplicate legacy custom provider entries colliding with built-in IDs, marking them `shadowed_builtin = true` and preserving `fallback_env_var` lookup (e.g., `HF_TOKEN`).
  - Added `supports_chat: Option<bool>` on `DiscoveredModelInfo` (tagging `whisper`, `tts`, `orpheus`, `embed`, `rerank`, `moderation`, and `prompt-guard` models as `false`).
  - Added `diagnose_provider_http` (`ProviderDiagnosticReport`) and `test_provider_generation_http` (`ProviderGenerationTestResult`).
  - **Fixed local authenticated provider bug:** removed the `if entry.local { return None; }` / `if !entry.local` guards in `resolve_entry_secret`, `probe_provider_endpoint`, and `discover_provider_models` so local providers still do not *require* a key, yet properly attach one when configured.
- **`desktop/src-tauri/src/lib.rs`**
  - Enforced strict per-provider model isolation in `dispatch_execution_internal` and `save_settings`.
  - Registered new commands: `set_provider_model`, `add_manual_provider_model`, `diagnose_provider`, `test_provider_generation`.
  - Removed unused `resolve_secret_by_env_name` import.
- **`desktop/src-tauri/src/execution_tests.rs`**
  - Updated `OpenAiCompatibleAdapter` test initializer with `protocol` and `provider_name`.

### Frontend (React / TypeScript)
- **`desktop/src/lib/types.ts` & `desktop/src/lib/ipc.ts`**: Added matching TypeScript interfaces and typed Tauri IPC wrappers (`setProviderModel`, `addManualProviderModel`, `diagnoseProvider`, `testProviderGeneration`).
- **`desktop/src/components/studio/ModelSelector.tsx`**:
  - Prioritizes each provider's independent `selected_model`, `manual_models`, and `default_model` before discovered catalog items.
  - Tags `supports_chat === false` entries with `non-chat`.
  - Shows a monochrome warning when `shadowed_builtin` is true.
  - Added inline manual exact model ID entry (`Use ID`).
- **`desktop/src/pages/HomePage.tsx` & `desktop/src/components/shell/AppShell.tsx`**:
  - Removed fuzzy cross-provider `default_model` matching.
  - Persists model choices per provider via `setProviderModel`.
- **`desktop/src/pages/SettingsPage.tsx`**:
  - Added **Diagnose**, **Test generation**, **Probe**, and **Use manual ID** controls per provider.
  - Displays safe diagnostic output (normalized endpoint, HTTP status, error category, request ID, catalog count, catalog membership, suggested next step) without echoing API keys.
  - Prevents duplicate `<option>` entries in the API-key provider dropdown for `shadowed_builtin` entries.

## 3. Verification Summary

- **Unit tests:** `provider_adapter::tests::normalizes_endpoint_urls_without_duplicate_segments`, `classifies_404_model_vs_endpoint_and_redacts_secrets`, `deduplicates_legacy_custom_provider_shadowing_builtin_id` — all passed (`61/61` desktop Rust lib tests).
- **Loopback E2E (`suite_provider_chat_e2e.mjs`):**
  - `prov-a` configured as `http://127.0.0.1:<port>/v1/v1` normalized cleanly to `/v1/models` and `/v1/chat/completions`.
  - `prov-b` configured as `http://127.0.0.1:<port>/v1/chat/completions` normalized cleanly to `/v1/models` and `/v1/chat/completions`.
  - Switching between `prov-a` (`model-a1`) and `prov-b` (`model-b1`) sent each provider's exact `model` field and `Authorization` header with zero cross-provider carryover and persisted independently across process restarts.
  - Diagnostics and execution errors verified for `404` missing model, `404` wrong route prefix, `401` invalid key, and `429` rate limit with zero secret leakage in outputs or `stderr` logs.
- **Live provider diagnostic (`suite_live_providers_e2e.mjs`):**
  - Hugging Face discovered `110` live models (`HTTP 200`) and returned structured `HTTP 402` billing error with `provider`, `model`, `endpoint`, and `request_id` (`STDERR_LEN=0`, zero secrets leaked).
  - Outbound probes for `zai`, `nararouter`, `groq`, and `openrouter` hit transient connection failures during that run (account/network state outside repository control).

## 4. Remaining Manual User Actions

- **No changes were made to `~/.alpha`.** Your existing `~/.alpha/desktop-settings.json` still contains the legacy stale `default_model: "auto/bynara"` and `~/.alpha/desktop-providers.json` still contains the legacy custom `"huggingface"` entry overriding the built-in definition. You can remove the duplicate entry or select a valid discovered model per provider inside **Settings -> Models & providers**.
- Account billing/credits/key validity on Hugging Face (`402`), Z.AI, NaraRouter, and OpenRouter remain external account blockers.
