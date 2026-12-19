# Security Policy

## Supported Versions

Security fixes target the current workspace version recorded in `Cargo.toml`.

| Version Line | Status | Notes |
| --- | --- | --- |
| `1.10.x` | Current | Matches `Cargo.toml` (`version = "1.10.0"`, `changelog/v1.10.0.json`) |
| `< 1.10.0` | Unsupported | Upgrade to the latest release once public releases are published |

> **Repository status note:** This policy is prepared for the public launch of
> ALPHA CODE. Once the canonical GitHub repository is published, enable GitHub
> Private Vulnerability Reporting in **Settings -> Security -> Code security**.

## Reporting a Vulnerability

**Do not open a public GitHub issue for a suspected security vulnerability.**

Instead, report vulnerabilities privately through one of the following channels
once configured for the public repository:

1. **GitHub Private Vulnerability Reporting** (preferred): use the **Report a
   vulnerability** button under the repository's **Security** tab.
2. **Maintainer security email**: configure and publish a monitored address
   here before public release. *(Note: existing source code references
   `gokulrajmisox@gmail.com`; verify mailbox ownership before listing it as the
   canonical security contact.)*

When submitting a report, please include:

- Affected version (`alpha --version`), OS, architecture, and build profile
- Subsystem involved (for example: `alpha-sys`, `alpha-vision`, MCP client/server,
  daemon IPC, `SetSessionEnv`, OAuth/account storage, `alpha-codemode`, or
  `alpha-serverless`)
- Minimal reproduction steps or proof of concept
- Potential security impact and suggested mitigation, if known

## Response Process

Maintainers aim to handle reports transparently and in good faith (these are
best-effort goals, not contractual SLAs):

1. **Triage:** Acknowledge receipt and verify reproducibility.
2. **Assessment:** Classify severity, affected platforms, and blast radius.
3. **Remediation:** Develop and test a minimal fix privately, including
   regression tests.
4. **Disclosure:** Coordinate a release and security advisory with reporter
   credit (if the reporter opts in).

## Scope and Known Limitations

Please review [docs/SECURITY.md](docs/SECURITY.md) for the full technical
security model. Key boundaries include:

- **In scope:** Privilege escalation or path traversal across daemon/client IPC
  (Unix sockets / Windows named pipes), credential leaks or broken ACLs on
  token storage, bypasses of `alpha-vision` `SafetyController` physical approval
  or `local_only` loopback checks, `alpha-codemode` QuickJS sandbox escapes,
  command injection in tool/MCP/SSH wrappers, and dependency vulnerabilities.
- **Explicitly documented non-guarantees:**
  - `SetSessionEnv` provides per-session subprocess environment isolation, **not**
    a security sandbox or secret-redaction system (see [docs/HARNESS.md](docs/HARNESS.md)).
  - MCP servers execute external processes or connect to remote endpoints you
    explicitly configure; only enable trusted MCP servers.
  - Physical-access attacks by another process running as the same OS user are
    generally outside the local daemon threat model.
  - Linux Wayland cannot enforce arbitrary synthetic input or global HUD
    exclusion without compositor portals; `alpha-vision` honestly reports those
    capabilities as unsupported.

## Security Checks in This Repository

- `scripts/security_preflight.sh` — secret-pattern scan, script permission
  check, and optional `cargo-audit` scan
- `.github/workflows/windows-secret-acl.yml` — Windows credential ACL regressions
- `.github/workflows/session-formal-verification.yml` & `verification/` — formal
  models (Kani, TLA+, Lean) for isolation and recovery invariants
- `crates/alpha-sys` — single audited boundary for `unsafe` OS FFI, guarded by
  `scripts/check_unsafe_budget.py`
