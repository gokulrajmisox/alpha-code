# Frequently Asked Questions (FAQ)

## What is ALPHA CODE?
ALPHA CODE (`alpha`) is a modular Rust multi-agent coding runtime featuring a
shared local daemon, terminal UI, provider-agnostic model discovery, MCP client
and server support, swarm orchestration, and the `alpha-vision` desktop
computer-use subsystem.

## Is ALPHA CODE Desktop included in this repository?
No. Per [../AGENTS.md](../AGENTS.md), ALPHA CODE Desktop lives in a separate
repository.

## What license does ALPHA CODE use?
Eligible first-party code is dual-licensed under **MIT OR Apache-2.0**
([../LICENSE-MIT](../LICENSE-MIT) and [../LICENSE-APACHE](../LICENSE-APACHE)).
Pre-existing components that already declare `MIT` (`crates/alpha-vision`,
`crates/alpha-gpui-components`, `sdk/typescript`, `sdk/npm/*`,
`packaging/crates-io-placeholder`, and vendored crates under `vendor/`) remain
under their declared `MIT` licenses. See
[LICENSE_COMPATIBILITY.md](LICENSE_COMPATIBILITY.md) and
[../THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md).

## Does `alpha` work completely offline or with local models?
Yes, when paired with a local inference endpoint such as Ollama or an
OpenAI-compatible loopback server (and `alpha-vision` supports `local_only`
loopback enforcement). You can also disable telemetry with
`ALPHA_NO_TELEMETRY=1`.

## Does `SetSessionEnv` sandbox untrusted shell commands?
No. `SetSessionEnv` only isolates subprocess environment maps per session (and
ephemerally in memory). It is **not** a security sandbox or secret-redaction
system. See [HARNESS.md](HARNESS.md).

## Why does the 9-view TUI Control Center not appear when I press `9`?
The renderer (`crates/alpha-tui-render/src/control_center.rs`) defines 9 tabs
(`Overview` through `Vision`), but the adapter
(`crates/alpha-tui/src/tui/control_center.rs`) currently maps keys `1`–`8` only
and is not yet wired into the main TUI event/render loop. It is tracked as
**Partially implemented** in [../ROADMAP.md](../ROADMAP.md).

## Why aren't Linux X11 / Wayland / macOS working in `alpha vision` yet?
Those backends currently define capability structures and return `bail!` errors
on live capture/input calls. Only the Windows backend and deterministic
`MockDesktopBackend` execute live actions in this snapshot.

## Can I contribute AI-assisted pull requests?
Yes. Per [../CONTRIBUTING.md](../CONTRIBUTING.md), AI-assisted and handwritten
contributions are held to the exact same correctness, testing, security, and
review standards.

## Where do I report a security vulnerability?
Privately—never in a public GitHub issue. Follow [../SECURITY.md](../SECURITY.md).

## Why are there no star, download, or CI badges in the README?
This snapshot is not yet published as a canonical public GitHub repository. We
do not display placeholder, fabricated, or unverified status badges.
