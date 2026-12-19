# Critical Provider Routing & Conversation Lifecycle Audit

**Date:** 2026-12-19  
**Scope:** Root-cause investigation of **BUG A** (providers returning HTTP 404 model-not-found) and **BUG B** (New Chat unable to create independent persisted conversations).  
**Method:** End-to-end inspection of `desktop/src-tauri/src/{provider_adapter,provider_registry,secret_store,lib,execution_harness,models}.rs`, `crates/alpha-memory/src/{schema,executions,store}.rs`, `desktop/src/{lib/app-store,lib/ipc,lib/types,pages/HomePage,pages/SettingsPage,components/shell/AppShell,components/shell/PromptComposer,components/studio/ModelSelector}.tsx`, plus read-only inspection of non-secret config keys in `~/.alpha/desktop-settings.json` and `~/.alpha/desktop-providers.json`.

---

## BUG A: Every Configured AI Provider Returns HTTP 404 (Model Not Found)

### Reproduction Steps
1. Configure a provider (or switch `default_provider` between `nara-router`, `zai-glm`, `huggingface`, `groq`, or `openrouter`).
2. Note `~/.alpha/desktop-settings.json` held `default_provider: "nara-router"` and `default_model: "auto/bynara"`.
3. Select a different provider or send a prompt without clearing the global model ID.
4. Observe HTTP `404` responses across providers.

### Confirmed Root Causes

| # | Root Cause | Affected Module(s) | Observed Incorrect Behavior |
| --- | --- | --- | --- |
| A1 | **Single global `default_model` shared across all providers** | `lib.rs` (`save_settings`, `dispatch_execution_internal`), `HomePage.tsx`, `desktop-settings.json` | No per-provider `selected_model` map exists. Switching provider retains the previous provider's model ID (e.g., `"auto/bynara"` sent to Z.AI / Hugging Face / Groq / OpenRouter → HTTP `404`). |
| A2 | **Custom provider ID collision & env-var shadowing** | `provider_registry.rs:build_provider_registry`, `secret_store.rs:env_var_for_provider`, `~/.alpha/desktop-providers.json` | Existing `desktop-providers.json` defines custom entry `id: "huggingface"` (with `default_model: "deepseek-ai/DeepSeek-V4.1-Flash"` and `env_var: "ALPHA_CUSTOM_HUGGINGFACE_API_KEY"`), colliding with built-in `"huggingface"` (`HF_TOKEN`). `registry.iter().find()` picks the first match unpredictably. `save_provider_key` rejects custom IDs (`nara-router`, `zai-glm`). |
| A3 | **Stale/non-existent default model IDs in user config & missing validation** | `desktop-providers.json` (`auto/bynara`, `deepseek-ai/DeepSeek-V4.1-Flash`), `provider_registry.rs` | `https://router.bynara.id/v1/models` does NOT contain `auto/bynara` (HTTP `404`). `https://router.huggingface.co/v1/models` serves `deepseek-ai/DeepSeek-V4.1-Flash-1214` (not un-suffixed ID). |
| A4 | **Blind URL concatenation (no normalization / duplicate-path guard)** | `provider_adapter.rs:343,766,1020,1188` | `format!("{}/chat/completions", base_url.trim_end_matches('/'))` creates `/v1/chat/completions/chat/completions` or `/v1/v1/chat/completions` if a user enters an endpoint with duplicate segments or trailing operation paths. |
| A5 | **Opaque HTTP 404 classification without diagnostic context** | `provider_adapter.rs:classify_http_status` | Returns generic `Provider HTTP 404: ...` with no provider name, sanitized endpoint path, model ID, `request-id` header, error code, or distinction between bad endpoint path vs. missing model vs. wrong provider/protocol. |
| A6 | **Hugging Face discovery doesn't surface chat-readiness cleanly** | `provider_registry.rs:parse_discovered_models_json` | Does not record whether a model has live inference providers or filter/flag non-chat modalities clearly, and does not persist discovered models or manual model entry per provider. |

### Proposed Corrections
1. Add `provider_selected_models: BTreeMap<String, String>` and `manual_models: BTreeMap<String, Vec<String>>` to `StoredSettings` (backward-compatible `#[serde(default)]`!). Every provider owns its own independent `selected_model`. Never carry over a model ID when switching providers, and never silently fall back to another provider or model.
2. Add **provider-aware endpoint normalization (`normalize_endpoint_url`)** in `provider_adapter.rs` and reuse it in `provider_registry.rs` (`discover` / `probe` / `diagnose`) so `/v1/v1/...`, `/chat/completions/chat/completions`, `/messages/messages`, `/api/chat/api/chat` are impossible.
3. Deduplicate built-in vs custom entries safely in `build_provider_registry` (never crash, never delete user file): rename/suffix conflicting legacy custom IDs in display or mark `shadowed_builtin` explicitly while preserving user custom `base_url` / `default_model` honestly, AND allow `save_provider_key` to resolve `env_var` for **custom providers** as well via `provider_registry`.
4. Enrich `classify_http_status` with `ProviderErrorContext { provider_id, provider_name, endpoint_path, model_id, request_id, protocol }` providing distinct diagnostics for `400`, `401`, `403`, `404` (endpoint path vs. model ID vs. wrong provider/protocol), `408`, `429`, `500`, `502/503/504`, plus sanitized structured logging (`provider_id`, `model_id`, `endpoint_path`, `http_status`, `request_id`, `execution_id`, `duration_ms`, `category` — zero secrets/headers/prompts).
5. Add `set_provider_model`, `diagnose_provider`, and `test_provider_generation` IPC commands and update `ModelSelector` to support independent per-provider selection, manual model ID entry, refresh, and full error diagnostics.

---

## BUG B: Cannot Create Independent Conversations / New Chat Shows Previous Chat

### Reproduction Steps
1. Open Home, submit a prompt in Chat A.
2. Click `New conversation` (only visible after first execution — no conversation sidebar exists!).
3. Switch between sessions, reload, or submit another prompt.
4. Observe stale drafts/attachments/UI state, duplicate or missing empty sessions, and no persisted conversation rows.

### Confirmed Root Causes

| # | Root Cause | Affected Module(s) | Observed Incorrect Behavior |
| --- | --- | --- | --- |
| B1 | **No `conversations` or `conversation_messages` tables in SQLite** | `crates/alpha-memory/src/schema.rs` (v3) | Conversations do not exist as database entities — only `execution_runs` grouped heuristically by `session_id` text. |
| B2 | **`newExecutionSession()` only mutates `localStorage`** | `desktop/src/lib/app-store.tsx:344-348` | No backend IPC call, no DB insert, empty conversations disappear on refresh or session list reload. |
| B3 | **`list_execution_sessions` SQL join defect** | `crates/alpha-memory/src/executions.rs:368-406` | `INNER JOIN ... ON r.session_id = agg.session_id AND r.created_at = agg.max_created` omits 0-message conversations and produces duplicate rows when timestamps tie. |
| B4 | **No conversation sidebar & hidden `New conversation` control** | `HomePage.tsx:298-328`, `AppShell.tsx` | Users have no real conversation sidebar with New Chat, rename, archive, delete, search, or stable active highlight. |
| B5 | **Cross-conversation transient & streaming leakage** | `HomePage.tsx`, `app-store.tsx:498-560` | Clicking `New conversation` does not reset `prompt`, `attachments`, `submitting`, or request generation guards. `alpha://execution-event` mutates global `executions` without gating stale async responses when switching conversations mid-stream. |

### Proposed Corrections
1. **SQLite Schema Migration v3 → v4** (with automatic `VACUUM INTO` backup before upgrading any existing non-memory DB!):
   - Add `conversations` (`id`, `title`, `project_id`, `provider_id`, `model_id`, `archived`, `created_at`, `updated_at`, `last_message_at`, `metadata_json`) with indexes.
   - Add `conversation_messages` (`id`, `conversation_id` FK `ON DELETE CASCADE`, `execution_id`, `role`, `content`, `provider_id`, `model_id`, `status`, `error_message`, `seq`, `created_at`, `updated_at`, `metadata_json`) with indexes and unique ordering.
   - Safely backfill existing `execution_runs` grouped by `session_id` into `conversations` + `conversation_messages` **without deleting or modifying any existing row**.
2. Implement complete authoritative Rust IPC commands: `create_conversation`, `list_conversations`, `get_conversation`, `rename_conversation`, `archive_conversation`, `delete_conversation`, `set_active_conversation`, `add_conversation_message`, `update_conversation_message`, `get_conversation_messages`, `search_conversations`.
3. Wire `dispatch_execution_internal` & `ExecutionManager` so every execution carries `conversation_id` (= `session_id`), ensures the conversation row exists, inserts user & assistant messages with unique UUIDs, updates assistant message content/status atomically on completion/failure/cancellation, and auto-generates a concise title from the first prompt when title is `"New chat"`.
4. Add a real monochrome **Conversation Sidebar** (integrated cleanly into the desktop rail in `AppShell.tsx`, visible/accessible from Home with `New chat`, search, rename, archive, delete confirmation, active highlight) plus **request-generation & conversation-ID guards** in `app-store.tsx` and `HomePage.tsx` so old async responses/streams NEVER appear in a newly created or switched conversation.

---

## Planned Regression Tests
- **Provider routing Rust tests:** URL normalization (duplicate `/v1`, trailing `/chat/completions`, `/messages`, `/api/chat`), exact outgoing URL/header/body capture against loopback mock servers, HTTP `400/401/403/404/408/429/500/502` diagnostic classification, per-provider independent `selected_model` persistence, custom provider key resolution & duplicate-ID safety.
- **Conversation DB & migration Rust tests:** v3 → v4 migration preserving existing runs with backup verification, creating 10+ unique conversations, message isolation across A/B, rename/archive/delete cascade, search, timestamp tie handling, startup stale reconciliation.
- **Native WebView2 E2E & Race tests (`suite_provider_chat_e2e.mjs`):** Provider A → discover → pick model → send → switch to Provider B → discover → pick different model → send → switch back to A (model preserved!) → verify outgoing URL/headers/model; invalid key/404/429/timeout; Create Chat A → send A1 → Create Chat B (verify empty!) → send B1 → switch A/B → rename A → delete test chat → **mid-stream switch from A to B verifying A's delayed chunks NEVER appear in B!** → restart verifying persistence!
