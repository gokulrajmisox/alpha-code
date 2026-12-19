# Contributing to ALPHA CODE

Thank you for your interest in contributing to **ALPHA CODE**. Contributions from
everyone are welcome—including first-time contributors, platform specialists,
technical writers, security researchers, and AI-assisted PRs held to the exact
same standards of correctness, clarity, and testing.

## Contribution Philosophy

- **Evidence over assumptions:** Verify behavior against the actual code and
  reproduce bugs before fixing them.
- **Focused, reviewable changes:** Keep pull requests scoped to one logical
  change so they can be reviewed and merged cleanly.
- **Merit-based review:** PRs are evaluated on correctness, tests, security,
  architecture, and maintainability—not contributor status.
- **AI-assisted contributions:** Welcome when you understand the diff, document
  assumptions/trade-offs, and validate the change with real checks.
- **Preserve attribution and safety:** Never remove third-party copyright
  notices, weaken `alpha-sys` unsafe boundaries, or commit secrets/tokens.

## Development Environment Setup

### Prerequisites

- **Rust toolchain** (edition `2024`; workspace verified locally on `rustc 1.100.1`) with `clippy` and `rustfmt`
- **Git**, **Python 3.11+** (for release/budget scripts), and a C/C++ compiler + `pkg-config` + OpenSSL on Linux/macOS
- **Node.js >= 20** & **npm** (only if working on `sdk/typescript/` or `telemetry-worker/`)
- **Windows:** See [docs/WINDOWS.md](docs/WINDOWS.md). Disable the POSIX rustc wrapper with `CARGO_BUILD_RUSTC_WRAPPER=""` (or `--config "build.rustc-wrapper=''"`).

### Optional Nix Development Shell

If you already use Nix, run `nix develop` from the repository root. `flake.nix`
provides Rust, Cargo, rustfmt, Clippy, rust-analyzer, the platform C/C++
compiler, CMake, Make, Perl, pkg-config, OpenSSL, Git, and ripgrep (plus
`libclang` via bindgen hook on macOS). It declares shells for `x86_64` and
`aarch64` Linux and macOS. This is a development environment for the CLI
repository, not ALPHA CODE Desktop or a Nix release package. The existing
non-Nix setup remains supported.

```sh
nix --extra-experimental-features 'nix-command flakes' develop
```

Inside the shell, use Cargo normally (or `justrust check` / `justrust test` if
you have `justrust` installed). `flake.lock` pins nixpkgs; `Cargo.lock` pins
Rust crates. To update the Nix pin deliberately:

```sh
nix flake update
nix flake check --all-systems
nix develop --command rustc --version
nix develop --command pkg-config --modversion openssl
nix develop --command cargo check
```

## Repository Structure

| Path | Purpose |
| --- | --- |
| `src/` | Root crate (`alpha-code`), CLI (`clap`), binaries (`alpha`, `alpha-harness`, `test_api`, dev benches) |
| `crates/` | 97 crate directories (`alpha-base`, `alpha-app-core`, `alpha-tui`, `alpha-vision`, `alpha-swarm-core`, `alpha-plan`, `alpha-sys`, `alpha-provider-*`, etc.) |
| `vendor/` | In-tree patched/vendored crates (`ratatui-alpha`, `mermaid-rs-renderer`, `agentgrep`) — preserve upstream notices |
| `sdk/typescript/` | TypeScript harness SDK (`@alpha-code/sdk`) and tests |
| `sdk/npm/` | Platform binary wrapper npm packages |
| `telemetry-worker/` | Cloudflare Worker telemetry backend (`wrangler`) |
| `verification/` | Formal models (Kani, TLA+, Lean) |
| `tests/` | Integration/E2E Rust and Python test suites |
| `scripts/` | Build, safety ratchet, security preflight, and release automation scripts |
| `docs/` | Architecture guides, runbooks, audits, plans, and proposals |
| `changelog/` | Structured JSON release entries (`v<version>.json` and `index.json`) |
| `assets/brand/` | Brand identity SVGs and guidelines |

## Branch Naming & Commit Conventions

- **Branches** (when using a fork or feature branch): `<type>/<short-kebab-summary>`
  - Examples: `fix/windows-pipe-reconnect`, `feat/vision-wayland-portal`, `docs/mcp-oauth-notes`, `perf/resume-search-cache`
- **Commit messages:** Clear, concise imperative subject line (<= 72 characters); Conventional Commit prefixes are encouraged (`feat:`, `fix:`, `docs:`, `refactor:`, `perf:`, `test:`, `chore:`, `security:`).
- **Git identity:** Use your real configured `user.name` and `user.email`. Never commit fabricated author metadata.
- **No forced history rewrites** on shared branches without maintainer authorization.

## Coding Standards

- Follow Rust `edition = "2024"` idioms and workspace lints defined in `Cargo.toml`:
  - `unsafe_op_in_unsafe_fn = "deny"`
  - `clippy::undocumented_unsafe_blocks = "deny"`
  - `clippy::multiple_unsafe_ops_per_block = "warn"`
- **Keep `unsafe` inside `crates/alpha-sys`.** All other crates expose safe Rust APIs; `scripts/check_unsafe_budget.py` enforces this ratchet.
- **TUI style (from [AGENTS.md](AGENTS.md)):** Compact UI chrome rows must never wrap—measure Unicode display cells and truncate with an ellipsis. Reuse the existing limit-bar renderer for usage indicators.
- **Provider model discovery:** Treat static model arrays as offline fallbacks, not release allowlists. Support cached prefetch, explicit refresh, and last-good fallback on failures.
- **No secrets or raw payloads:** Never commit `.env` files, OAuth tokens, API keys, or private captures.

## Formatting, Linting & Quality Gates

Run the relevant checks before opening a PR (matching `.github/workflows/ci.yml`):

```sh
# Format check
cargo fmt --all -- --check

# Module declarations & safety ratchets
python3 scripts/check_module_files.py
python3 scripts/check_code_size_budget.py
python3 scripts/check_test_size_budget.py
python3 scripts/check_panic_budget.py
python3 scripts/check_unsafe_budget.py
python3 scripts/check_swallowed_error_budget.py
python3 scripts/check_dependency_boundaries.py
python3 scripts/check_wildcard_reexport_budget.py

# Check & clippy (on Windows add --config "build.rustc-wrapper=''")
cargo check --locked --all-targets --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings

# Secret & security preflight
bash scripts/security_preflight.sh
```

## Testing Requirements

- Always add or update regression tests for bug fixes and behavior changes.
- Run focused crate tests during iteration:
  ```sh
  cargo test --locked -p <crate-name>
  ```
- For TypeScript SDK changes:
  ```sh
  cd sdk/typescript && npm run check
  ```
- For synthetic runtime/benchmark prompts, isolate `ALPHA_HOME`, `TMPDIR`, `--socket`, and set `ALPHA_TEST_SESSION=1` so user session history is never polluted (see [AGENTS.md](AGENTS.md)).
- On Windows, pass `--config "build.rustc-wrapper=''"` when invoking Cargo directly.

## Issues vs Pull Requests

- Open an issue to report a bug, discuss an idea, or align on a large design change before investing heavy implementation effort.
- Use the structured forms in `.github/ISSUE_TEMPLATE/`.
- Every PR must link to an existing issue (for example, `Closes #123`), enforced by `.github/workflows/require-issue.yml`.
- Do not submit security vulnerabilities in public issues—follow [SECURITY.md](SECURITY.md).

## Pull Request Workflow & Review Process

1. Fork or branch from the default branch (`main` or `master`).
2. Implement your scoped change with tests and documentation updates.
3. Run formatting, linting, relevant tests, and any affected budget scripts.
4. Complete every section of `.github/PULL_REQUEST_TEMPLATE.md`.
5. **CI execution:** Pull requests to `main` or `master` trigger the full matrix in `.github/workflows/ci.yml` (superseded PR runs cancel automatically). Direct branch pushes do not trigger the full matrix. At 07:17 UTC the nightly workflow requests CI for `master` if no run exists yet. Maintainers can request missing CI without tagging:
   ```sh
   git fetch origin master
   python3 scripts/remote_release.py request-ci --sha "$(git rev-parse origin/master)"
   ```
   See [release checks](docs/PUBLIC_RELEASE_BUILDS.md#release-authorization-and-frozen-dependencies) for exact-commit requirements.
6. **Review criteria:** Maintainers review for correctness, security, tests, architecture fit, and maintainability. Revisions are requested constructively; passing CI alone does not guarantee merge, and author status does not affect merge eligibility.

## Documentation Contributions

- Docs describing current implemented behavior belong in top-level `docs/*.md`.
- Speculative designs and future trackers belong in `docs/plans/` or `docs/proposals/`.
- Point-in-time reviews belong in `docs/audits/` or `docs/benchmarks/`.
- Validate all relative Markdown links and Mermaid diagram syntax before submitting.
- Never describe planned, stubbed, or experimental functionality as completed.

## Bug Reports, Feature Proposals & Security

- **Bugs:** Use `.github/ISSUE_TEMPLATE/bug_report.yml` with redacted logs and exact reproduction steps.
- **Features & Integrations:** Use `feature_request.yml` or `integration_request.yml`.
- **Security-sensitive changes:** Clearly flag `alpha-sys`, auth/OAuth, credential ACLs, IPC, `alpha-vision` safety gates, or `alpha-codemode` changes in the PR template, and report active vulnerabilities privately per [SECURITY.md](SECURITY.md).

## Contributor Recognition

See [CONTRIBUTORS.md](CONTRIBUTORS.md) and [AUTHORS.md](AUTHORS.md) for how
contributions are acknowledged. All verified attribution is preserved in Git
history, release notes, and `NOTICE`.

## Licensing for Contributions

Unless you explicitly state otherwise, eligible first-party contributions are
submitted under the dual **MIT OR Apache-2.0** license (`LICENSE-MIT` and
`LICENSE-APACHE`). Contributions to components that carry an existing `MIT`
declaration (for example, `crates/alpha-vision`, `crates/alpha-gpui-components`,
`sdk/typescript`, or vendored crates) remain under those components' declared
licenses. See [docs/LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md).
No CLA or DCO is currently enforced pending an explicit maintainer decision.
