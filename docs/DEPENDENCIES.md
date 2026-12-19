# Dependencies

Overview of ALPHA CODE's dependency footprint across Rust, vendored forks,
TypeScript/Node, and optional native libraries. For full per-crate license
expressions, see [../THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md).

## Rust Workspace Summary (`Cargo.toml` / `Cargo.lock`)

- **Workspace members:** `99` (root `alpha-code`, 95 crates under `crates/`,
  plus 2 patched crates under `vendor/ratatui-alpha/`).
- **Standalone / excluded crates:** `crates/alpha-gpui-components`,
  `packaging/crates-io-placeholder`, `vendor/mermaid-rs-renderer`,
  `vendor/agentgrep`.
- **Total `Cargo.lock` packages:** `1,048` (`102` local/workspace/path,
  `946` external registry crates).

## Core Direct Dependencies (Root `Cargo.toml`)

| Category | Key Crates |
| --- | --- |
| Async runtime & streaming | `tokio`, `futures`, `async-trait`, `tokio-stream` |
| HTTP / TLS / WebSocket | `reqwest` (rustls), `rustls` (`aws_lc_rs`), `tokio-tungstenite` |
| Serialization & CLI | `serde`, `serde_json`, `toml`, `uuid`, `clap`, `chrono`, `anyhow` |
| Terminal UI | `ratatui` (`0.30` + `vendor/ratatui-alpha` patch), `crossterm`, `unicode-width` |
| Auth / utilities | `sha2`, `hex`, `open`, `tempfile` |
| Platform-specific | `libc` (Unix), `windows-sys` (Windows), `global-hotkey` / `objc2*` / `block2` (macOS), `alpha-harness-api-server` (Unix) |
| Optional / feature-gated | `tikv-jemallocator` (`jemalloc`), `alpha-pdf` (`pdf`, default), `alpha-provider-bedrock` (`bedrock`, default), `tract-onnx` + `tokenizers` (`embeddings`, opt-in) |

## Vendored / Patched Crates (`vendor/`)

| Path | Version | Purpose | Notes |
| --- | --- | --- | --- |
| `vendor/ratatui-alpha/` | `ratatui-core 0.1.0`, `ratatui-widgets 0.3.0` | Per-frame hot-path optimizations wired via `[patch.crates-io]` | Divergences marked `// ratatui-alpha:` |
| `vendor/mermaid-rs-renderer/` | `0.3.1` | Pure-Rust Mermaid diagram renderer | Includes `LICENSE` (MIT) |
| `vendor/agentgrep/` | `0.2.0` | Lexical code search/retrieval CLI for agents | Missing standalone `LICENSE` file |

## JavaScript / TypeScript Dependencies

- **`sdk/typescript/` (`@alpha-code/sdk`):**
  - Runtime: `ajv` (`^8.20.0`, transitive: `fast-deep-equal`, `fast-uri`, `json-schema-traverse`, `require-from-string`)
  - Optional: 6 `@alpha-code/alpha-*` platform binary packages
  - Dev: `typescript` (`^5.7.2`, locked `5.9.3`), `@types/node` (`^22.10.2`, transitive `undici-types`)
- **`telemetry-worker/` (`private: true`):**
  - Dev: `wrangler` (`^4`, no lockfile present in snapshot)

## Dependency Hygiene Commands

```sh
# Check lockfile consistency
cargo metadata --locked --format-version 1 > /dev/null

# Find unused Cargo dependencies (CI uses cargo-machete)
cargo machete

# Vulnerability audit (also in .github/workflows/security-audit.yml)
cargo audit
cd sdk/typescript && npm audit --omit=dev --audit-level=high
```
