# Regression Test Report — Provider Routing & Conversation Repair

**Date:** 2026-12-19
**Binary Tested:** `D:\alpha-code-main\desktop\src-tauri\target\release\alpha-code-desktop.exe`
**Isolation:** All mutating E2E tests ran inside temporary `ALPHA_HOME` and `WEBVIEW2_USER_DATA_FOLDER` paths under `D:\alpha-tools\tmp\`. Real `~/.alpha` data was never modified or deleted.

## 1. Automated Build & Unit Test Results

| Suite | Command | Result | Details |
|---|---|---|---|
| `alpha-memory` lib | `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path D:\alpha-code-main\Cargo.toml -p alpha-memory --lib` | **PASS** | `3 passed; 0 failed` (`0.06s`) — CRUD isolation, search, cascade delete, v3->v4 migration + backup |
| `alpha-code-desktop` lib | `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path D:\alpha-code-main\desktop\src-tauri\Cargo.toml --lib` | **PASS** | `61 passed; 0 failed` (`0.40s`) — includes URL normalization, 404 model vs endpoint classification, secret redaction, legacy custom-provider deduplication, execution harness tests 01-20 |
| Frontend typecheck & build | `npm run typecheck; npm run build` (`desktop/`) | **PASS** | `tsc --noEmit` clean, `tsc -b && vite build` clean (`10.09s`, 8176 modules) |
| Release desktop build | `cargo build --offline --release --config "build.rustc-wrapper=''" --manifest-path D:\alpha-code-main\desktop\src-tauri\Cargo.toml --features tauri/custom-protocol` | **PASS** | Built cleanly (`1m 09s`, 0 errors, 3 pre-existing dead-code warnings) |

## 2. Isolated Loopback E2E Suite (`suite_provider_chat_e2e.mjs`)

**Result:** **11 / 11 PASS**, `consoleErrors: []`, `exceptions: []`.

| Check | Status | Verified Behavior |
|---|---|---|
| `urlNormalizationAndDiscovery` | **PASS** | `prov-a` (`.../v1/v1`) and `prov-b` (`.../v1/chat/completions`) both normalized to `/v1/models` and discovered exact catalogs (`model-a1,model-a2` and `model-b1,model-b2`) |
| `independentProviderSelection` | **PASS** | `provider_selected_models` stores `prov-a: model-a1` and `prov-b: model-b1` independently |
| `providerARouting` | **PASS** | Outgoing request hit `POST /v1/chat/completions` on `prov-a` with `model: "model-a1"`, matching Bearer auth, and returned `REPLY_FROM_A:model-a1:` |
| `providerBRoutingAndIsolation` | **PASS** | Chat B started empty (`0` messages), switched to `prov-b`, hit `POST /v1/chat/completions` on `prov-b` with `model: "model-b1"` (no `model-a1` leak) |
| `errorDiagnosticsAndNoKeyLeak` | **PASS** | Verified `404` missing model (`selected_model_in_catalog: false`), `404` wrong route prefix, `401` invalid key, and `429` rate limit diagnostics with zero secret leaks |
| `manualModelAndGenTest` | **PASS** | Added manual model ID `model-a2` and verified `test_provider_generation` returned `ok: true` with `model-a2` output preview |
| `streamingCancel` | **PASS** | Cancelled live slow SSE execution via `cancel_execution`; persisted immutable `CANCELLED` status |
| `midStreamRaceIsolation` | **PASS** | Started slow SSE stream in Chat A, switched active view to Chat B, waited for completion; verified Chat A chunks never appeared in Chat B DOM or DB |
| `tenUniqueChatsRenameDeleteSearch` | **PASS** | Renamed Chat A, created 10 additional unique chats (12 total), deleted `Batch Chat 5`, searched `"Renamed"` (returned only Chat A) |
| `restartPersistence` | **PASS** | Terminated and relaunched `alpha-code-desktop.exe` against same `ALPHA_HOME`: 11 chats survived, rename persisted, deleted chat stayed deleted, per-provider model selections persisted |
| `noSecretsInLogs` | **PASS** | Verified neither mock provider key appeared in phase 1 or phase 2 `stderr` logs |

## 3. Defects Discovered & Fixed During Testing

1. **Local authenticated proxy auth drop (`provider_registry.rs`):** First loopback E2E run returned `HTTP 401` on `prov-a` because `resolve_entry_secret`, `probe_provider_endpoint`, and `discover_provider_models` skipped credentials whenever `entry.local == true`. Fixed all three guards, re-ran tests (`61/61`), rebuilt release binary, and verified `11/11` E2E pass.
2. **Duplicate `ModelSelector` helper edit:** Caught by `tsc --noEmit` before build; cleaned up duplicate `handleSaveManualModel` definitions and restored `useEffect` timer cleanup.
3. **Minor visual polish (`HomePage.tsx`):** Screenshot inspection of `shot_prov_chat_sidebar_dark.png` showed the active chat title text repeated beside the identical first chip on Home. Suppressed the duplicate text when the active chat is already shown in the top 3 chips.
4. **Type safety (`app-store.tsx`):** Cast `ConversationMessageRecord.status` when passing to `isTerminalExecutionStatus`.
5. **E2E harness fixes (test script only):** Updated `get_execution` -> `get_execution_detail`, relaxed prompt echo check for `[Mode: Assist]` prefix, and switched Node 24 SSE teardown listener from `req.on("close")` to `res.on("close")`.

## 4. Live Provider Sanity Check (`suite_live_providers_e2e.mjs`)

| Provider | Discovery | Execution | Status |
|---|---|---|---|
| Hugging Face | `HTTP 200`, `110` live models | `HTTP 402` (account pre-paid credits required) | **Verified diagnostic** (rich error with `provider`, `model`, `endpoint`, `request_id`, zero key leak) |
| Z.AI, NaraRouter, Groq, OpenRouter | Unreachable during test run (`error sending request`) | Skipped | **External network/account state** |

`consoleErrors: []`, `exceptions: []`, `STDERR_LEN=0`.

## 5. Visual Verification

- Verified `shot_prov_chat_sidebar_dark.png` (`1280x800`): strict monochrome dark theme, zero blue accents, zero `backdrop-blur`, crisp Geist typography, visible `CHATS` sidebar with `+ New`, search, `Batch Chat 10..6, 4..1` (`5` deleted), `Chat A Renamed` (`6 msg`), `WORKSPACES` section, header showing active provider's independent `model-a1`, and non-overlapping composer.
- **Note:** Final release rebuild for the 3-line `HomePage.tsx` duplicate-chip-label polish (`task-2590`) completed cleanly (`tsc --noEmit` clean, Vite build `9.82s`, release binary `1m 35s`, exit code `0`).
