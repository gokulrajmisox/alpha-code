## Summary

<!-- Concise summary of what this PR changes and why. -->

## Problem Addressed

<!-- Describe the bug, gap, or motivation. -->

## Implementation Details

<!-- Key design decisions, trade-offs, edge cases, and why this approach fits. -->

## Related Issue

<!-- Required by .github/workflows/require-issue.yml (e.g. Closes #123). -->
Closes #

## Changes Made

- [ ] Code changes
- [ ] Tests added / updated
- [ ] Configuration / schema changes
- [ ] Documentation updates

## Testing Performed

<!-- List exact commands run and summarize results (never fabricate outputs). -->

```sh
# e.g. cargo test --locked -p <crate>
# e.g. cargo clippy --locked --all-targets --all-features -- -D warnings
```

## Screenshots / Recordings

<!-- Include before/after screenshots or terminal recordings for UI/TUI/vision changes. Write "N/A" if not applicable. -->

## Breaking Changes

- [ ] No breaking changes
- [ ] Yes — migration steps documented below:

## Security Implications

- [ ] Does NOT touch `crates/alpha-sys`, auth/OAuth, credential ACLs, IPC, `alpha-vision` safety gates, or `alpha-codemode`
- [ ] Touches a security-sensitive boundary (describe threat analysis and mitigation below)

## Documentation Updates

- [ ] Updated relevant docs in `docs/` or root markdown files
- [ ] No documentation changes required

## Contributor Checklist

- [ ] PR is focused on a single logical change
- [ ] Formatted with `cargo fmt --all -- --check` (when Rust files changed)
- [ ] No secrets, tokens, `.env` files, or private session transcripts included
- [ ] Existing third-party license notices and copyright headers are preserved
- [ ] Eligible first-party contributions are licensed under `MIT OR Apache-2.0` (or the target component's existing declared license)
- [ ] Did not mark planned, stubbed, or experimental work as completed
