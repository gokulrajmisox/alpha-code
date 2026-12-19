# Installation

> **Release status note:** Prebuilt public release downloads depend on the
> canonical public GitHub repository being published. Building from source is
> the verified installation path for this snapshot.

## Prerequisites

| Requirement | Notes |
| --- | --- |
| **Rust toolchain** | Edition `2024` required; snapshot verified on `rustc 1.100.1` |
| **Git** | Needed for Git tools, worktrees, and release scripts |
| **C/C++ compiler, CMake, Make, Perl, pkg-config, OpenSSL** | Required by native crates on Linux/macOS (provided by `flake.nix`) |
| **Python 3.11+** | Optional; required for CI/budget/release scripts |
| **Node.js >= 20** | Optional; only for `sdk/typescript/` and `telemetry-worker/` |

## Build from Source

### Linux & macOS

```sh
cargo build --locked --release --bin alpha
./target/release/alpha --version
```

For Linux/macOS developers using Nix, `nix develop` supplies the native build
toolchain pinned by `flake.lock` (see [../CONTRIBUTING.md](../CONTRIBUTING.md)).

### Windows (PowerShell)

`.cargo/config.toml` enables a POSIX shell wrapper (`scripts/rustc-parallel-frontend`).
On native Windows, disable it via `--config "build.rustc-wrapper=''"` or by
setting `$env:CARGO_BUILD_RUSTC_WRAPPER = ""`:

```powershell
cargo build --config "build.rustc-wrapper=''" --locked --release --bin alpha
.\target\release\alpha.exe --version
```

See [WINDOWS.md](WINDOWS.md) for Windows toolchain and MSVC/gnullvm notes.

## Optional Cargo Features

Defined in root `Cargo.toml`:

| Feature | Default? | Purpose |
| --- | --- | --- |
| `pdf` | Yes | PDF extraction via `alpha-pdf` |
| `bedrock` | Yes | AWS Bedrock provider runtime (`alpha-provider-bedrock`) |
| `jemalloc` | No | `tikv-jemallocator` with tuned arena/decay settings |
| `jemalloc-prof` | No | Adds jemalloc profiling support (`prof_active:false` at startup) |
| `embeddings` | No | Local ONNX embeddings (`tract-onnx` + `tokenizers`; heavy compile) |
| `dev-bins` | No | Benchmark & probe binaries (`session_memory_bench`, `memory_recall_bench`, `mermaid_side_panel_probe`, `tui_bench`) |
| `linux-compat-vendored-openssl` | No | Internal release feature for CentOS 7 glibc 2.17 compatibility |
| `mmdr-size-api` | No | Forwards `alpha-tui/mmdr-size-api` |

Disable defaults if you want a leaner build without PDF/Bedrock:

```sh
cargo build --release --no-default-features --bin alpha
```

## Channel Layout

Per [../AGENTS.md](../AGENTS.md):

- **Linux / macOS:** launcher `~/.local/bin/alpha`, source build channel
  `~/.alpha/builds/current/alpha`, stable channel `~/.alpha/builds/stable/alpha`,
  immutable versions `~/.alpha/builds/versions/<version>/alpha`.
- **Windows:** launcher `%LOCALAPPDATA%\alpha\bin\alpha.exe`, stable channel
  `%LOCALAPPDATA%\alpha\builds\stable\alpha.exe`, immutable versions
  `%LOCALAPPDATA%\alpha\builds\versions\<version>\alpha.exe`.

Ensure `~/.local/bin` precedes `~/.cargo/bin` in `PATH` on Unix.

## TypeScript SDK (`sdk/typescript`)

```sh
cd sdk/typescript
npm ci
npm run build
```

Note that `alpha api-bridge` is Unix-only (`#[cfg(unix)]`).
