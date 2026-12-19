# Release Process Overview

This page summarizes ALPHA CODE's release process and points to the canonical
runbooks already maintained in this repository:

- [../RELEASING.md](../RELEASING.md) — full exact-SHA CI gate, tagging,
  fast-mode staging, and post-publication verification procedures
- [PUBLIC_RELEASE_BUILDS.md](PUBLIC_RELEASE_BUILDS.md) — frozen dependency and
  platform matrix details
- [UPDATE_CHANNELS.md](UPDATE_CHANNELS.md) — channel layout (`stable`,
  `current`, `canary`, immutable `versions/<version>/`)
- [../changelog/README.md](../changelog/README.md) — structured JSON changelog
  entry schema (`changelog/v<version>.json` and `changelog/index.json`)
- [../sdk/typescript/RELEASING.md](../sdk/typescript/RELEASING.md) — publishing
  `@alpha-code/sdk`

## High-Level Release Gate Sequence

```mermaid
flowchart LR
    Src["Merge reviewed changes<br/>to main/master"] --> Meta["Prepare Cargo.toml &<br/>changelog/vX.Y.Z.json"]
    Meta --> Pre["Preflight checks<br/>(fmt, locked, budgets, security)"]
    Pre --> Push["Push release commit<br/>(no tag yet)"]
    Push --> CI["Exact-SHA CI green<br/>(.github/workflows/ci.yml)"]
    CI --> Tag["Tag & dispatch<br/>.github/workflows/release.yml"]
    Tag --> Verify["Verify checksums &<br/>release-provenance.json"]
```

## Core Invariants

1. **Exact-SHA CI requirement:** Official releases require successful CI for
   the exact tagged commit (`scripts/check_release_ci.py`).
2. **Pre-release licensing & attribution check:** Before cutting the first
   public release from a new repository, resolve every open item in
   [LICENSE_COMPATIBILITY.md](LICENSE_COMPATIBILITY.md) (missing `vendor/`
   `LICENSE` files, remaining 297 uncached Cargo crates, and ownership
   reconciliation).
3. **Never publish unauthorized releases:** Maintainers must explicitly
   authorize commits, tags, pushes, releases, and repository visibility changes.
4. **Update `CHANGELOG.md`:** Keep the root [../CHANGELOG.md](../CHANGELOG.md)
   index aligned with `changelog/index.json`.
