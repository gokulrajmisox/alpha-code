# Authors

This file records authorship strictly verified from files present in this
repository snapshot. Because no `.git` history is included in this archive,
commit-level authorship cannot be independently audited here and must **not**
be inferred or fabricated.

## Maintainer & Repository Identity

- **Project identity in workspace:** ALPHA CODE (`alpha`, `alpha-code`)
- **Repository reference in existing `README.md`:** `https://github.com/gokulrajmisox/alpha-code`
- **Repository references in source code, workflows, and manifests:** `https://github.com/alpha-code/alpha-code` (`alpha-code.dev`, `www.alpha.sh`, `solosystems.dev`)

> **Action required before public launch:** Reconcile the canonical repository
> owner/organization and record verified copyright holder details after
> restoring full Git history or confirming rights across each component.

## Verified Authors & Attributions Present in Repository Files

| Component / Path | Recorded Author / Attribution | Source File |
| --- | --- | --- |
| `sdk/typescript/` | Jeremy Huang | `sdk/typescript/package.json` (`"author": "Jeremy Huang"`) |
| `vendor/mermaid-rs-renderer/` | mermaid-rs-renderer contributors (2026) | `vendor/mermaid-rs-renderer/LICENSE`, `Cargo.toml` (`https://github.com/1jehuang/mermaid-rs-renderer`) |
| `vendor/ratatui-alpha/` | Florian Dehau `<work@fdehau.com>`, The Ratatui Developers | `vendor/ratatui-alpha/ratatui-core/Cargo.toml`, `ratatui-widgets/Cargo.toml` |
| `vendor/agentgrep/` | agentgrep authors (exact copyright holder not listed in vendored directory) | `vendor/agentgrep/Cargo.toml` |
| `crates/alpha-vision/` (architectural reference) | Clean-room Rust implementation referencing `lymvista/DeskDive` v0.3.0 design | `docs/ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md` |

## Additional Provenance Notes

- No `Copyright` headers appear inside first-party `.rs` files in `src/` or
  `crates/` in this snapshot (one test file,
  `crates/alpha-import-core/tests/claude_adversarial.rs`, notes
  `Authored by swarm Worker C (dolphin).`).
- Residual identifiers indicating upstream/prior lineage exist on disk (for
  example, `JCODE` in `crates/alpha-base/src/skill_tests.rs`, `/home/jeremy/`
  in `score_shard.py`, and `solosystems.dev` in `src/cli/account.rs`).
- See [NOTICE](NOTICE), [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md), and
  [docs/LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md) for details.
