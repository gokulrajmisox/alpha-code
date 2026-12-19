# ALPHA CODE Desktop — Initial E2E Audit

**Date:** 2026-12-19  
**Repository:** `D:\alpha-code-main` (branch `main`, base commit `d9608b8` + uncommitted `provider_registry.rs` fix)  
**Scope:** Pre-repair inspection of frontend, Tauri 2 backend, provider adapters, execution harness, multi-agent runtime, ALPHA VISION, voice engine, persistence, and security boundaries.

---

## 1. Architecture Discovered

- **Desktop Shell:** Tauri 2 (`desktop/src-tauri/tauri.conf.json`, identifier `dev.alphacode.desktop`, `crate-type = ["rlib"]`, NSIS bundling enabled, CSP locked to `'self'`, `127.0.0.1:*`, `ipc:`, `http://ipc.localhost`).
- **Rust Backend (`#![forbid(unsafe_code)]`):** 20 modules under `desktop/src-tauri/src/` integrating workspace crates `alpha-agent-runtime`, `alpha-memory`, `alpha-product`, `alpha-swarm-core`, `alpha-sys`, and `alpha-vision`.
- **Frontend:** React 19.1, TypeScript 5.8, Vite 6.3, Tailwind CSS v4 (`@tailwindcss/vite`), Framer Motion 12, Lucide icons, `@tanstack/react-virtual` (installed, previously unused in model lists), locally bundled `@fontsource/geist-sans` and `@fontsource/geist-mono`.
- **Existing Test Suite:** 56 desktop Rust unit tests (`execution_tests.rs` 20 lifecycle tests + module tests), `alpha-memory` (7 tests), `alpha-vision` (19 tests, 1 ignored live PaddleOCR). No Jest/Vitest frontend unit test runner configured in `desktop/package.json`.

---

## 2. Initial Feature Inventory & Classification

| Subsystem | Feature | Initial Classification | Notes |
| --- | --- | --- | --- |
| Shell & Brand | Floating dual-brand header (`ALPHA CODE` / `ALPHA VISION`), theme toggle, rail, inspector, command palette | Implemented (needs studio polish) | Uses `backdrop-blur-sm` (minor glassiness); product switcher lacks smooth shared-layout transition |
| Typography & Color | Geist Sans/Mono, monochrome CSS tokens (`#08090B` / `#FFFFFF` / `#F4F4F2` / `#141416`) | Implemented (1 stale copy bug) | `SettingsPage.tsx:363` still mentions `"electric blue"` |
| Model Selector | Composer bottom model trigger & popover | Partially implemented | Only lists `default_model` per provider; does not load/cache live `/models` discovery, no provider rail, no recent models, no capability hover strip, no virtualization |
| Provider Registry | 14 built-in + custom OpenAI-compatible providers, OS keyring vault, `/models` discovery | Implemented (2 prior live bugs fixed + 1 consistency bug) | `groq` & `nararouter` defaults updated in working tree; `discover_provider_models` checks keyring before `env::var` and skips legacy read-only env fallback |
| Agent Harness | Deterministic 14-state lifecycle, SQLite v3 persistence, bounded retries/timeouts/loop guards, startup reconciliation | Implemented and unit-verified (needs live + security hardening) | 20 Rust tests pass; Groq live execution passed in prior run |
| Multi-Agent UI | `AgentsPage` live daemon control + `AgentRelay` + `ContextMeter` | Partially implemented | `agent_profiles` IPC exists in backend, but UI lacks a real **AgentComposer** builder to create/edit/remove/configure role blueprints & models |
| Prompt Composer | Multiline auto-grow, attachments, drag/drop, paste, voice, Enter/Shift+Enter, Stop | Broken (listener churn bug) | `PromptComposer.tsx:458` `useEffect` omits dependency array — re-subscribes Tauri voice listeners on every keystroke/render! Also lacks `(providerId, model)` tuple tracking |
| ALPHA VISION | Embedded monitor capture, DPI, change-gating, 4 modes, SafetyController, `AgentGate`, `FloatingCommandBar` | Implemented (3 UI bugs) | `VisionPage.tsx:363` uses nonexistent `type-page-title` class; line 463 raw `<select>` loses chevron; line 781 modal ignores `Escape`; modes use 2×2 grid instead of horizontal studio selector |
| Voice Engine | `cpal` mic capture, VAD, Whisper CLI / local HTTP STT, Windows SAPI / Piper TTS, `Ctrl+Alt+Space` PTT | Implemented (CLI binaries optional) | Whisper/Piper CLIs not guaranteed on host; Windows SAPI works natively |
| Projects & Files | Create/import/pin/archive/restore/remove, file tree, read redaction, git status, tests | Implemented (3 security/reliability gaps) | `lib.rs` `is_sensitive_path` misses `protected-canary.txt`, `/.aws/`, `.git/`, `id_rsa`, `id_ed25519`, `*.kdbx`; `read_workspace_file` doesn't re-check canonicalized symlink targets; `run_shell_in_dir` has no timeout |
| Execution Tools | `read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`, `write_file`, `run_command` | Implemented (security gaps) | `resolve_workspace_path` skips deepest-ancestor canonicalization for non-existent files; `read_file`/`write_file` don't block sensitive paths; `run_command` lacks catastrophic wipe guard |
| Secret Redaction | `logger.rs::redact_secrets` | Partially implemented | Masks `sk-`, `fgd_`, `fga_`, `AIza`, `ghp_`, `gho_`, `Bearer`, `*_API_KEY=`; misses `hf_`, `gsk_`, `xai-`, `nvapi-`, `glpat-`, and JSON-formatted `"api_key":"..."` / `"token":"..."` |
| Tool/Daemon Pause | `TaskControlAction::Pause` | Intentionally unsupported | Verified daemon protocol lacks pause variant; UI honestly documents `Stop` / `Wake` / `Resume` / `Retry` / `Reassign` |
| Background Vision | Non-foreground isolated cursor control | Intentionally unsupported | Returns honest `background_unavailable`; never spoofs foreground moves as background |
| Frontend Unit Tests | Vitest / Jest scripts | Missing | No unit test script in `desktop/package.json` |
| Code Signing | Signed NSIS installer | Blocked | Requires external code-signing certificate and explicit human approval |

---

## 3. High-Priority Defects Identified for Immediate Repair

1. **[HIGH — Performance/Race] `PromptComposer.tsx:458-484`:** Missing dependency array causes `listen("alpha://voice-event")` and `listen("alpha://voice-ptt-triggered")` to tear down and re-register on every render/keystroke (and leaks if unmounted before `listen()` resolves).
2. **[HIGH — Security] `desktop/src-tauri/src/execution_tools.rs`:** `resolve_workspace_path` can miss symlinked parent directory escapes for new files; `read_file`/`write_file` do not block `.env`/`.aws`/`.git`/`*.pem`/`*.key`/`credentials`/`protected-canary.txt`; `run_shell_cancellable` lacks catastrophic wipe refusal.
3. **[HIGH — Security] `desktop/src-tauri/src/lib.rs:202, 1164, 1275`:** `is_sensitive_path` misses `/.aws/` (for absolute Windows attachment paths), `.git/`, `protected-canary.txt`, `id_rsa`, `id_ed25519`, `*.kdbx`; `read_workspace_file` doesn't validate canonicalized symlink targets against `is_sensitive_path` or reject `Prefix`/`RootDir`; `run_shell_in_dir` has no timeout or `stdin(Stdio::null())`.
4. **[MEDIUM — Security] `desktop/src-tauri/src/logger.rs:48`:** `redact_secrets` misses `hf_`, `gsk_`, `xai-`, `nvapi-`, `glpat-`, and JSON-keyed secret fields.
5. **[MEDIUM — Consistency] `desktop/src-tauri/src/provider_registry.rs:739`:** `discover_provider_models` / `probe_provider_endpoint` should resolve `env::var` → keyring → legacy read-only env consistently with `secret_store::resolve_secret_by_env_name`.
6. **[MEDIUM — UX/Studio] `PromptComposer.tsx` + `HomePage.tsx`:** Track `{ providerId, model }` explicitly and replace flat default-only model popover with spatial studio `ModelSelector` + `ProviderSelector` using real live discovery & caching + `@tanstack/react-virtual`.
7. **[MEDIUM — UX/Studio] `AgentsPage.tsx`:** Add real `AgentComposer` backed by `list_agent_profiles` / `save_agent_profile` / `remove_agent_profile`.
8. **[LOW — UI Bugs] `VisionPage.tsx` & `SettingsPage.tsx`:** Fix `type-page-title` → `type-page`, replace raw `<select>` with `<Select>`, add `Escape` handler to expanded preview modal, upgrade mode picker to horizontal `VisionModeSelector`, update stale `"electric blue"` copy in `SettingsPage.tsx:363`.
