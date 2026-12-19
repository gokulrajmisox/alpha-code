# License Compatibility & Provenance Audit Report

**Audit date:** 2026-12-19  
**Snapshot audited:** `D:\alpha-code-main` (workspace package `alpha-code` `1.10.0`, **no `.git` directory**)  
**Target root license model:** Dual `MIT OR Apache-2.0` for **eligible first-party code only** (`LICENSE-MIT` + `LICENSE-APACHE`).

> This report is an engineering audit grounded in on-disk files, **not legal
> advice**. Consult qualified legal counsel before public redistribution or
> relicensing of mixed-provenance code.

---

## 1. Executive Summary

- **Root license files created:** `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, and
  `THIRD_PARTY_LICENSES.md`. Both MIT and Apache-2.0 are standard OSI-approved
  open-source licenses; ALPHA CODE does **not** use a custom license.
- **Compatibility verdict for dual `MIT OR Apache-2.0`:** Technically compatible
  with all **649 inspected** Cargo registry crates (including `MPL-2.0`
  file-level weak copyleft crates and dual `Apache-2.0 OR GPL-2.0-only`
  `self_cell`) and all inspected `sdk/typescript` npm dependencies.
- **Critical legal / provenance blockers before claiming sole dual-licensing:**
  1. **No `.git` history** is present, so per-file authorship cannot be verified.
  2. **Mixed-provenance identifiers** exist in source, manifests, docs, and tests.
  3. **Existing `MIT`-only declarations** were preserved untouched and **not**
     overwritten.
  4. **Two vendored MIT directories** (`vendor/ratatui-alpha/`,
     `vendor/agentgrep/`) are **missing their standalone `LICENSE` files**.
  5. **297 of 946** external `Cargo.lock` crates were not in the local offline
     Cargo cache and still need inspection via `cargo-deny` / `cargo-license`.

---

## 2. Evaluation of Dual `MIT OR Apache-2.0`

| Criterion | Assessment |
| --- | --- |
| Rust ecosystem fit | Standard default (`tokio`, `serde`, `clap`, `anyhow`, etc.) |
| Patent grant | Apache-2.0 provides explicit contributor patent license & retaliation clause |
| Downstream flexibility | Consumers may elect MIT (maximum compatibility, e.g. GPLv2) or Apache-2.0 |
| Custom license risk | None — both are standard OSI-approved SPDX identifiers |
| Can it be applied to every file immediately? | **No** — only to files where all copyright holders have rights and consent |

---

## 3. Existing License Metadata Preserved (Not Overwritten)

| Path | Existing Declaration | Status |
| --- | --- | --- |
| `crates/alpha-vision/Cargo.toml` | `license = "MIT"` | Preserved unchanged |
| `crates/alpha-gpui-components/Cargo.toml` | `license = "MIT"` | Preserved unchanged |
| `sdk/typescript/package.json` | `"license": "MIT"`, `"author": "Jeremy Huang"` | Preserved unchanged |
| `sdk/npm/*/package.json` (6 packages) | `"license": "MIT"` | Preserved unchanged |
| `packaging/crates-io-placeholder/Cargo.toml` | `license = "MIT"` | Preserved unchanged |
| `vendor/mermaid-rs-renderer/LICENSE` | `MIT` (Copyright (c) 2026 mermaid-rs-renderer contributors) | Preserved unchanged |
| `vendor/ratatui-alpha/*/Cargo.toml` | `license = "MIT"` (Florian Dehau, The Ratatui Developers) | Preserved unchanged (**`LICENSE` file missing**) |
| `vendor/agentgrep/Cargo.toml` | `license = "MIT"` | Preserved unchanged (**`LICENSE` file missing**) |
| Root `Cargo.toml` | No `license` / `authors` / `repository` field | Left unset pending ownership verification |

---

## 4. Uncertain Ownership & Provenance Register

These items prevent bulk-relicensing or bulk-stamping `SPDX-License-Identifier: MIT OR Apache-2.0` across all 2,724 existing `.rs` files without maintainer verification:

1. **Absence of `.git` history:** No commit graph, signed commits, or author
   history exists in `D:\alpha-code-main`.
2. **Prior / external author references verified on disk:**
   - `sdk/typescript/package.json`: `"author": "Jeremy Huang"`
   - `score_shard.py`: references `/home/jeremy/alpha-transcript-export/...`
   - `crates/alpha-base/src/skill_tests.rs`: contains literal string `JCODE`
   - `docs/images/high-level.png` & `docs/images/swarm.png`: display `jcode` and
     `jcode.sock`
   - `docs/ALPHA_CODE_AUDIT_AND_ARCHITECTURE.md`: notes Phase 0 rebranding
   - `src/cli/account.rs` & `crates/alpha-base/src/account_login.rs`: reference
     `alpha-code.dev`, `www.alpha.sh`, and `solosystems.dev`
   - 20+ source, workflow, and package files reference `github.com/alpha-code/alpha-code`,
     whereas the prior `README.md` referenced `github.com/gokulrajmisox/alpha-code`
   - `vendor/mermaid-rs-renderer/Cargo.toml`: `https://github.com/1jehuang/mermaid-rs-renderer`
   - `crates/alpha-import-core/tests/claude_adversarial.rs`: comment
     `Authored by swarm Worker C (dolphin).`
3. **Why bulk SPDX headers were NOT applied to existing `.rs` files:**
   - Applying `MIT OR Apache-2.0` to `crates/alpha-vision` or
     `crates/alpha-gpui-components` would conflict with their existing `MIT`
     `Cargo.toml` metadata.
   - Applying `MIT OR Apache-2.0` to unverified-provenance files under `src/`
     and `crates/` could falsely represent relicensing rights before copyright
     ownership is audited (contrary to the principle *"do not relicense code
     without the necessary rights"*).
   - Once per-file ownership is confirmed, apply `// SPDX-License-Identifier: MIT OR Apache-2.0`
     to confirmed dual-licensed files and `// SPDX-License-Identifier: MIT` to
     MIT-only components (for example, via a small reviewable PR per crate).

---

## 5. Third-Party Dependency Compatibility Findings

### Inspected Cargo Registry Crates (649 / 946)

- **Standard permissive (`MIT`, `Apache-2.0`, dual `MIT/Apache-2.0`, `BSD-*`, `ISC`, `Zlib`, `Unlicense`, `0BSD`, `BSL-1.0`, `MIT-0`, `BlueOak-1.0.0`, `CC0-1.0`):** Compatible with `MIT OR Apache-2.0`.
- **Weak file-level copyleft (`MPL-2.0`):**
  - `dyn-eq@0.1.3`, `option-ext@0.2.0`
  - **Assessment:** Compatible when linked/used unmodified as separate crates; modifications to those crates' own files must remain under `MPL-2.0` and source availability requirements apply to those files upon distribution.
- **Dual copyleft/permissive (`Apache-2.0 OR GPL-2.0-only`):**
  - `self_cell@1.3.0`
  - **Assessment:** Compatible by electing **`Apache-2.0`**. Record this election in CI (`cargo-deny` allowlist).
- **Special / non-standard permissive:**
  - `terminfo@0.9.0` (`WTFPL`) — permissive/informal; review if corporate policy flags `WTFPL`.
  - `webpki-roots@1.0.10` (`CDLA-Permissive-2.0`) — CA root data license; compatible for redistribution with notices preserved.
  - `Unicode-3.0` (18 crates), `Unicode-DFS-2016` (`finl_unicode`, `wezterm-bidi`), `aws-lc-sys` / `aws-lc-rs` / `ring` (`ISC` + `Apache-2.0` + `BSD-3-Clause` + `MIT`) — compatible; retain copyright/notice attributions in binary distributions.

### Uninspected Cargo Registry Crates (297 / 946)

These packages were absent from the local Windows Cargo cache (largely Unix,
macOS, optional, or dev dependencies). Run `cargo-deny check licenses` or
`cargo-license` in a connected multi-platform CI environment and update
[../THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md) before public binary
distribution.

### npm Dependencies

- `sdk/typescript/package-lock.json`: all resolved registry packages are `MIT`,
  `BSD-3-Clause`, or `Apache-2.0` (dev-only `typescript`). Fully compatible.
- `telemetry-worker/package.json`: `private: true`, devDep `wrangler@^4` (no
  lockfile present; verify if ever distributed publicly).

---

## 6. Patent & Trademark Considerations

- **Patents:** Apache-2.0 includes an express patent license (Section 3) with
  defensive termination; MIT does not expressly address patents. No patent
  filings or freedom-to-operate analysis were performed during this audit.
- **Trademarks:** Apache-2.0 Section 6 explicitly excludes trademark grants.
  The name **ALPHA CODE** and brand marks under `assets/brand/` are not
  automatically licensed for confusingly similar third-party branding. Perform
  a trademark clearance search before commercial use or package registration.
- **Third-party marks:** Names such as Anthropic, Claude, OpenAI, Codex, Google,
  Gemini, AWS, Bedrock, GitHub, Copilot, Cursor, Ollama, DeepSeek, Ratatui, and
  others belong to their respective owners and are used purely nominatively to
  describe compatibility.

---

## 7. Remediation Checklist Before Public Release

1. Restore verbatim `LICENSE` files into `vendor/ratatui-alpha/` and
   `vendor/agentgrep/`.
2. Complete a connected `cargo-deny check licenses` run covering all **297**
   uncached crates across Linux, macOS, and Windows targets.
3. Verify copyright ownership for all legacy/rebranded code and reconcile
   upstream attribution obligations (`MIT` requires preserving original
   copyright and permission notices in all copies or substantial portions).
4. Set `license` / `repository` fields in root `Cargo.toml` once ownership and
   canonical repository URL are finalized.
5. Decide explicitly on whether to adopt a DCO or CLA (none is currently active).
6. Run a trademark check on "ALPHA CODE" before publishing crates/npm packages.
