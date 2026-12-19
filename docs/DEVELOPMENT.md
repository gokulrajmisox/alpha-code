# Development Guide

Practical contributor guide for building, checking, testing, and debugging
**ALPHA CODE** locally. Policy and PR rules live in
[../CONTRIBUTING.md](../CONTRIBUTING.md).

## Fast Build & Check Workflow

### Linux / macOS

```sh
cargo check --locked -p alpha-swarm-core
cargo test --locked -p alpha-swarm-core
cargo fmt --all -- --check
```

### Windows (PowerShell)

```powershell
cargo test --config "build.rustc-wrapper=''" --locked -p alpha-swarm-core
cargo test --config "build.rustc-wrapper=''" --locked -p alpha-vision
```

`.cargo/config.toml` sets `rustc-wrapper = "scripts/rustc-parallel-frontend"`
(a POSIX shell script) and `jobs = 4` to keep peak compile RSS bounded. Override
concurrency with `CARGO_BUILD_JOBS` when you have ample RAM.

## Understanding Crate Boundaries

- Keep `unsafe` code strictly inside `crates/alpha-sys`.
- Put lightweight shared types/logic in leaf crates (`alpha-swarm-core`,
  `alpha-plan`, `alpha-protocol`, `alpha-config-types`) rather than bloating
  `alpha-base` or `alpha-app-core`.
- Provider runtime crates (`alpha-provider-*-runtime`) sit downstream of
  `alpha-base` so provider edits do not trigger full-spine rebuilds.
- Validate architectural boundaries with:
  ```sh
  python3 scripts/check_dependency_boundaries.py
  ```

See [CRATE_OWNERSHIP_BOUNDARIES.md](CRATE_OWNERSHIP_BOUNDARIES.md) for full
layering rules.

## Quality & Budget Ratchets

CI runs these scripts in `.github/workflows/ci.yml`:

- `scripts/check_module_files.py` — ensures `mod x;` declarations resolve
- `scripts/check_code_size_budget.py` — prevents oversized source file growth
- `scripts/check_test_size_budget.py` — prevents oversized test file growth
- `scripts/check_panic_budget.py` — tracks panic-prone usage
- `scripts/check_unsafe_budget.py` — tracks `unsafe` outside `crates/alpha-sys`
- `scripts/check_swallowed_error_budget.py` — tracks swallowed errors
- `scripts/check_wildcard_reexport_budget.py` — tracks wildcard re-exports
- `scripts/check_warning_budget.sh` — enforces compiler warning budget
- `scripts/security_preflight.sh` — secret-pattern & script-mode checks

## Testing Against an Isolated Daemon

Because `alpha run` attaches to the shared daemon (`~/.alpha/builds/shared-server/alpha`),
a freshly compiled binary is not automatically active for normal sessions. Test
changes safely without touching user sessions:

```sh
cargo build --profile selfdev
root=$(mktemp -d)
export ALPHA_HOME="$root/home" TMPDIR="$root/tmp" ALPHA_TEST_SESSION=1
mkdir -m 700 "$ALPHA_HOME" "$TMPDIR"
./target/selfdev/alpha run --no-update --socket "$root/server.sock" "ping"
```

Remove `$root` only after the isolated daemon and background tasks exit.

## Formal Verification

Models and harnesses live under `verification/`:

- `verification/kani/` — Kani proofs (isolation, session policy)
- `verification/tla/` — TLA+ specs (`HostedIsolation.tla`, `ReloadRecovery.tla`, `TurnIsolation.tla`)
- `verification/hosted/` — Lean models (`Vault.lean`, `Worker.lean`, `Policy.lean.in`)
- `verification/model_routing/` — model routing catalog checks

## Debugging Tips

- `crate::logging::info` writes to a log file, not stderr; use temporary
  `eprintln!` for quick tracing and remove it before opening a PR.
- `alpha-vision` tests use `MockDesktopBackend` so they run reliably without a
  physical display.
- On Unix, resolve `~/.alpha/builds/shared-server/alpha` with `readlink -f`
  before inspecting binary strings or timestamps.
