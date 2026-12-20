# Redesign Verification & E2E Test Report

**Branch:** `feat/opencode-acp`  
**Bundle:** `desktop/src-tauri/target/release/bundle/nsis/ALPHA CODE_0.1.0_x64-setup.exe` (`6.68 MiB`)

## 1. Automated Static & Unit Checks

| Check | Command | Result |
| --- | --- | --- |
| Frontend TypeScript | `npm run typecheck` (`tsc --noEmit`) | **PASS** (0 errors) |
| Frontend Production Build | `tsc -b && vite build` | **PASS** (8,193 modules transformed in `12.54s`) |
| Rust Unit & Integration Tests | `cargo test --offline --config "build.rustc-wrapper=''" --manifest-path desktop/src-tauri/Cargo.toml --lib` | **PASS** (`74 passed; 0 failed` in `9.17s`) |
| Release NSIS Bundle | `npx tauri build --bundles nsis -- --offline --config "build.rustc-wrapper=''"` | **PASS** (`ALPHA CODE_0.1.0_x64-setup.exe`, `6.68 MiB`, 0 warnings in modified files) |

## 2. Live Multi-Server WebView2 E2E Verification

Executed against the freshly compiled release executable (`desktop/src-tauri/target/release/alpha-code-desktop.exe`) using an isolated temporary `ALPHA_HOME` (`D:\alpha-tools\tmp\redesign-e2e-*`) and **4 real local OpenAI-compatible HTTP mock servers** (`mock-orch`, `mock-worker`, `mock-vision`, `mock-text-only`). Real `~/.alpha` was never modified.

| Scenario | Verified Outcome |
| --- | --- |
| Orchestration popover (`Orch` button) | **PASS** (`orchPopoverVisible: true`, `escClosedOrch: true` via Escape key) |
| Model Selector (`Select model` button) | **PASS** (`modelSelectorVisible: true`, shows `LOCAL`, `66k · tools · stream`, `free (verified)`, star favorite toggle) |
| Persisted Orchestrator + Per-Agent assignment + Disabled worker | **PASS** (`savedOrchConfig: true`, `assignment_mode: "per_agent"`, `disabled_agent_ids: ["reviewer"]`) |
| Live Multi-Agent DAG execution (`multi_agent: true`) | **PASS** (`status: "COMPLETED"`): `mock-orch` received **2 calls** (`orchestrator-plan` + `orchestrator-synthesize`, `model: "orch-alpha-1"`); `mock-worker` received **1 call** (`developer`, `model: "dev-beta-2"`); `reviewer` was skipped completely; `mock-vision` and `mock-text-only` received **0 calls** |
| Strict ALPHA VISION model isolation | **PASS**: `jarvis_set_vision_model("mock-vision", "eye-gamma-vision")` kept `desktop-orchestration.json` unchanged (`mock-orch/orch-alpha-1`); `vision_analyze_screen` hit ONLY `mock-vision` with `model: "eye-gamma-vision"` and `hasImage: true` (`orchHitCountAfterVision: 2`) |
| Honest text-only model rejection in Vision | **PASS**: selecting `mock-text-only/plain-chat-99` returned `"Selected ALPHA VISION model 'Mock Text Only/plain-chat-99' does not support vision/image inputs. Pick a vision-capable model in ALPHA VISION's model selector."` with **`textOnlyServerHits: 0`** (no silent fallback) |
| Persistence & Secret Hygiene | **PASS**: `favorite_models: ["mock-orch::orch-alpha-1"]`, `recent_models` count `1`, `conversation_models` count `1`, `desktop-jarvis.json` stores `vision_model_id: "eye-gamma-vision"`, zero `api_key` strings in either file |
| Console & Uncaught Page Errors | **PASS**: `consoleErrors: []`, `pageErrors: []` |

## 3. Visual QA Captures (Dark & Light)

- `redesign_home_orch_dark.png` — Home with Orchestration popover open (monochrome Geist dark, team presets, assignment mode, worker toggles).
- `redesign_model_selector_dark.png` — Dual-rail Model Selector with verified capability metadata, `LOCAL` & `free (verified)` tags, star favorites.
- `redesign_vision_dark.png` — `#/vision` showing independent `mock-vision/eye-gamma-vision` selector filtered strictly to vision-capable models.
- `redesign_home_light.png` — Clean monochrome light theme with active conversation header (`Orch E2E Test`), active model badge, and `Orch` composer control.

## 4. Known Non-Blocking Notes

- 3 pre-existing `dead_code` warnings remain in untouched modules (`execution_harness.rs`, `execution_types.rs`, `voice_intent.rs`).
- Provider live inference against external paid APIs still depends on user-configured API keys / OpenCode account authentication.
