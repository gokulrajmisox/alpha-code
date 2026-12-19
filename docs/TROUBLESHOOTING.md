# Troubleshooting

Common issues encountered when building or running **ALPHA CODE** from source.

## Build Failures

### Windows: `scripts/rustc-parallel-frontend` fails to execute
`.cargo/config.toml` specifies a POSIX shell wrapper. Disable it on native
Windows:

```powershell
cargo build --config "build.rustc-wrapper=''" --locked --release --bin alpha
```

Or set `$env:CARGO_BUILD_RUSTC_WRAPPER = ""` in your shell session. See
[WINDOWS.md](WINDOWS.md) for toolchain guidance.

### High memory usage or OOM while compiling
`Cargo.toml` pins `opt-level = 3` for heavy third-party crates even in dev
builds, and `.cargo/config.toml` limits direct `cargo` calls to `jobs = 4`.
Lower parallelism further if needed:

```sh
CARGO_BUILD_JOBS=2 cargo build --locked --bin alpha
```

### Missing OpenSSL / `libclang` on Linux or macOS
Install system development packages (`pkg-config`, OpenSSL dev headers, C/C++
toolchain, CMake; `libclang` on macOS for CoreAudio) or enter `nix develop`.

## Runtime & Daemon Issues

### Changes I compiled do not appear when running `alpha run`
`alpha run` connects to the already-running shared daemon. Either reload the
daemon after updating the installed binary or test against an isolated socket
and `ALPHA_HOME` (see [DEVELOPMENT.md](DEVELOPMENT.md)).

### Stale socket or unresponsive background server
Inspect status or force-stop only when you are ready to drop live sessions:

```sh
alpha server reload
# Last resort (terminates in-flight sessions):
alpha server stop --force
```

### Provider errors or missing models
Run the built-in offline and catalog diagnostics:

```sh
alpha provider-doctor <provider> --tier offline
alpha provider-doctor <provider> --tier catalog
```

If a provider uses dynamic discovery, a failed refresh keeps the last-good
cached catalog rather than clearing your list. See [PROVIDER_DOCTOR.md](PROVIDER_DOCTOR.md).

### MCP server fails to connect or authenticate
Test the server directly without invoking an LLM:

```sh
alpha mcp list
alpha mcp test <server-name>
alpha mcp login <server-name> --no-browser
```

### `alpha vision` reports unsupported operations on Linux or macOS
In snapshot `1.10.0`, only Windows (`win32-gdi-dwm`) and `MockDesktopBackend`
implement live capture/input operations. `linux_x11.rs`, `linux_wayland.rs`,
and `macos.rs` report capabilities and return `bail!` errors on live calls. Use
`alpha vision mcp --mock` or `alpha vision ui --mock` when developing or
testing outside Windows.

## Reporting Unresolved Issues

Before filing a bug report via `.github/ISSUE_TEMPLATE/bug_report.yml`, collect:
- `alpha --version`
- OS, architecture, shell, and terminal emulator
- Redacted error output (strip all API keys, tokens, and private paths)
