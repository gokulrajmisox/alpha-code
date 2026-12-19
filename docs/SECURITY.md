# Technical Security Architecture

This document describes ALPHA CODE's technical security boundaries, controls,
and explicit non-guarantees. For vulnerability disclosure procedures, see the
root [../SECURITY.md](../SECURITY.md).

## Security Principles

1. **Minimize `unsafe` surface:** All `unsafe` OS FFI belongs in
   `crates/alpha-sys`, enforced by workspace lints (`unsafe_op_in_unsafe_fn = "deny"`,
   `clippy::undocumented_unsafe_blocks = "deny"`) and
   `scripts/check_unsafe_budget.py`.
2. **Human-in-the-loop desktop control:** `crates/alpha-vision` is built with
   `#![forbid(unsafe_code)]` and routes both UI and MCP actions through
   `SafetyController`.
3. **Fail-closed configuration & explicit trust:** Remote MCP servers, custom
   proxies, and local credential stores avoid silent fallbacks that leak secrets.
4. **Honest capability reporting:** Unsupported OS guarantees (such as Wayland
   synthetic input or unimplemented non-Windows `alpha-vision` backends) are
   reported explicitly rather than simulated.

## Subsystem Security Controls

### 1. Local Daemon & IPC (`crates/alpha-transport`, `crates/alpha-storage`)
- Unix sockets and Windows named pipes isolate local client-daemon traffic.
- Credential storage uses hardened directory/file permissions on Unix and Windows
  ACL hardening (tested by `.github/workflows/windows-secret-acl.yml`).
- Session leases prevent conflicting concurrent ownership.

### 2. ALPHA VISION Safety State Machine (`crates/alpha-vision/src/safety.rs`)
- States: `IDLE -> OBSERVING -> EXECUTING -> VERIFYING`, plus `PAUSED`,
  `REVIEWING`, `STOPPED`, and `FAILED`.
- Single-controller `DesktopSessionLease` prevents competing agents from driving
  the desktop simultaneously.
- Destructive actions enter `REVIEWING` and require a `PhysicalApprovalToken`
  that cannot be satisfied via MCP or synthetic input.
- Physical user mouse/keyboard input triggers automatic pause; Double-Escape
  triggers emergency stop and releases held keys/buttons.
- Stale coordinate/geometry checks validate window state before input
  injection.
- `VisionModelRouter` checks `is_loopback_url` when `local_only` mode is enabled
  to prevent unintended external image egress.

### 3. Shell & Destructive Command Gating
- `crates/alpha-command-risk` and `crates/alpha-app-core/src/tool/bash_destructive_gate.rs`
  classify risky shell invocations.
- Formal isolation and turn-cancellation invariants are modeled in
  `verification/kani/`, `verification/tla/`, and `verification/hosted/`.

### 4. MCP Client & Server Trust Model
- Stdio MCP servers execute local binaries under your OS user account with your
  configured environment.
- Remote Streamable HTTP/SSE MCP servers receive requests you configure and may
  use OAuth/PKCE tokens or `${VAR}` header expansion.
- `alpha vision mcp` exposes 8 typed `desktop_*` tools; every call passes
  through `SafetyController`.

### 5. `alpha-codemode` QuickJS Sandbox
- Embedded `rquickjs` runtime for filtering/transforming tool output before
  entering model context. Platform-gated off on FreeBSD and
  `x86_64-pc-windows-gnullvm`. Treat as experimental/defense-in-depth, not a
  VM-grade security boundary against hostile native code.

### 6. Telemetry Privacy
- Controlled via `ALPHA_NO_TELEMETRY`. Documented fields and exclusions live
  in [../TELEMETRY.md](../TELEMETRY.md).

## Explicit Non-Guarantees

- **`SetSessionEnv` is NOT a sandbox:** As documented in
  [HARNESS.md](HARNESS.md), child commands can still print, write, or transmit
  environment variables, and overrides are ephemeral across restarts.
- **Same-user processes:** Another program executing as the same OS user may
  inspect process environments, local sockets, or files accessible to that user.
- **Configured third-party endpoints:** Data sent to cloud model providers or
  remote MCP servers leaves the local machine under those vendors' terms.
- **Wayland sandboxing:** Arbitrary synthetic input and HUD exclusion cannot be
  guaranteed on Wayland without compositor-specific portals.

## Automated Verification & Audits

- `scripts/security_preflight.sh` (secret-pattern scan + script permissions + optional `cargo-audit`)
- `.github/workflows/security-audit.yml` (secret scan, `cargo audit`, `npm audit`)
- `.github/workflows/windows-secret-acl.yml` (Windows ACL regressions)
- `.github/workflows/session-formal-verification.yml` (formal models)
