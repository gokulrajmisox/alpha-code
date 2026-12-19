# ALPHA CODE Desktop — Security Test Report

**Date:** 2026-12-19  
**Scope:** Static audit, Rust unit tests, and isolated native WebView2 IPC boundary checks against `alpha-code-desktop.exe`.

---

## 1. Security Controls Verified (`PASS`)

| Control | Mechanism & Location | Verification Evidence | Status |
| --- | --- | --- | --- |
| Memory safety (no unsafe Rust) | `#![forbid(unsafe_code)]` in `desktop/src-tauri/src/lib.rs:1` | Clean debug test & release compilation | `PASS` |
| Content Security Policy (CSP) | `default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; connect-src 'self' http://127.0.0.1:* ipc: http://ipc.localhost` (`tauri.conf.json`) | Inspected; no remote CDN font/script origins | `PASS` |
| Minimal Tauri capabilities | `desktop/src-tauri/capabilities/default.json` grants only `core:default`, `dialog:default`, and explicit window show/hide/focus/position/drag/close permissions | Inspected; zero arbitrary shell plugin exposure | `PASS` |
| OS credential vault & write-only UI | `keyring` v3 (`windows-native`) in `secret_store.rs`; UI clears draft after save | Unit tests (`validates_and_rejects_bad_keys`, `maps_supported_providers_only`, `reads_legacy_env_read_only_without_deletion`) | `PASS` |
| Zero secret leakage in live testing | 5 provider keys read strictly in memory into isolated child env vars and scrubbed | `STDERR_LEN=0`, `consoleErrors: []`, zero key values logged/persisted | `PASS` |
| Secret redaction in logs/errors | `logger.rs::redact_secrets` masks `sk-`, `fgd_`, `fga_`, `AIza`, `ghp_`, `gho_`, `hf_`, `gsk_`, `xai-`, `nvapi-`, `glpat-`, `Bearer`, `*_API_KEY=`, and JSON secret keys | Unit test `redacts_common_secret_patterns` (`ok`) | `PASS` |
| Agent profile `api_key_ref` guard | `agent_profiles.rs` enforces `is_safe_env_var_name` (uppercase ASCII + digits + `_`, `<= 64`) | Unit tests (`sk-`, `hf_`, `gsk_` rejected) + live IPC rejected `hf_ShouldBeRejected123` | `PASS` |
| Workspace boundary & path traversal | `lib.rs::read_workspace_file` & `execution_tools.rs::resolve_workspace_path` block `..`, drive prefixes, roots, and symlink escapes (including deepest existing ancestor for new files) | Unit test `rejects_parent_and_absolute_traversal` + live IPC `../outside-secret.txt` blocked | `PASS` |
| Protected/sensitive file blocking | `is_sensitive_path` & `is_protected_workspace_path` block `.env`, `.env.*`, `protected-canary.txt`, `desktop-secrets.env`, `.git/*`, `.aws/*`, `/.aws/`, `credentials/*`, `*.pem`, `*.key`, `*.pfx`, `*.kdbx`, `id_rsa`, `id_ed25519`, `auth.json` | Unit test `blocks_protected_paths_and_destructive_shell_commands` + live IPC redacted `.env`, `protected-canary.txt`, `.aws/credentials` and refused attaching `.aws/credentials` & `protected-canary.txt` | `PASS` |
| Destructive shell wipe guard | `is_destructive_shell_command` blocks `rm -rf /`, `rm -rf ~`, `format c:/d:`, `diskpart`, `del /f /s /q c:\`, `rd /s /q c:\`, `remove-item -recurse -force c:\` | Unit test + live IPC `run_workspace_command("rm -rf /")` refused | `PASS` |
| Bounded command execution | `run_shell_in_dir` sets `stdin(Stdio::null())`, `120s` timeout, and `kill_process_tree(pid)` | Compiled & verified via unit/E2E suite | `PASS` |
| ALPHA VISION confirmation integrity | `vision_confirm` propagates HTTP 409; `AgentGate` cannot settle on failure; `Background` returns honest `background_unavailable` | Rust tests `vision_confirm_propagates_409_and_succeeds_on_200` + `guide_dry_run_and_background_never_execute_actions` + live E2E | `PASS` |
| Local-only voice privacy | Cloud STT blocked when `privacy_mode == "local_only"` or wake-word active; password windows blocked | Unit tests `settings_persist_and_cloud_stt_blocked_in_local_only_mode` + `wake_phrase_strips_locally_and_secret_windows_block` | `PASS` |

---

## 2. Residual Findings & Notes (`WARN` / `BLOCKED`)

- **Shell command heuristic scope:** `is_destructive_shell_command` stops obvious root/drive wipes, but general workspace commands executed via `run_workspace_command` or `run_command` still rely on user trust / Review-mode gating (blocked completely in `review`/Plan mode). Prompt-injection defense for arbitrary shell strings remains defense-in-depth rather than OS-level sandboxing.
- **Unsigned binary / installer:** `NSIS` installer code signing requires an external certificate and explicit human approval (`BLOCKED`).
- **Workspace clippy disallowed_methods:** Repo-root `clippy.toml` recommends `alpha_env::var`/`alpha_env::home_dir` over `std::env::var`/`dirs::home_dir`, which the standalone `desktop/src-tauri` crate does not currently depend on (no functional security impact; noted for future alignment).
- **Offline dependency vulnerability audit (`cargo audit` / `npm audit`):** Not executed in this offline pass (`NOT TESTED`).
