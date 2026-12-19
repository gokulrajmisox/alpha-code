# Support

Thank you for using **ALPHA CODE**.

## Where to Get Help

| Need | Recommended Channel |
| --- | --- |
| Setup, configuration, or workflow questions | Check [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md), [docs/CONFIGURATION.md](docs/CONFIGURATION.md), [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md), and [docs/FAQ.md](docs/FAQ.md) first |
| General usage questions | Open a **Question** issue using `.github/ISSUE_TEMPLATE/question.yml` (or GitHub Discussions once enabled) |
| Reproducible bugs | Open a **Bug report** using `.github/ISSUE_TEMPLATE/bug_report.yml` |
| Performance regressions | Open a **Performance issue** using `.github/ISSUE_TEMPLATE/performance_issue.yml` |
| Feature or integration proposals | Use `feature_request.yml` or `integration_request.yml` |
| Documentation gaps or typos | Use `documentation.yml` or submit a focused pull request |
| Security vulnerabilities | **Do not open a public issue.** Follow [SECURITY.md](SECURITY.md) |

## Reporting Useful Bugs

Include enough context for someone else to reproduce the problem:

- `alpha --version` output and commit hash (if built from source)
- OS, architecture, shell, and terminal emulator
- Provider and MCP configuration (with **all API keys, tokens, and secrets removed**)
- Minimal reproduction steps, expected behavior, and actual behavior
- Relevant redacted logs (see [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md))

## Support Boundaries

- **Community / best-effort:** ALPHA CODE is maintained openly without guaranteed
  response-time SLAs unless separately agreed.
- **No secret sharing:** Never paste OAuth tokens, API keys, raw `~/.alpha/`
  auth files, or private session transcripts containing credentials into issues.
- **Third-party providers & MCP servers:** Issues caused by upstream provider
  outages, rate limits, billing limits, or third-party MCP servers should be
  reported to the respective upstream vendor unless ALPHA CODE mis-handles the
  response or error.
- **Desktop app separation:** Per [AGENTS.md](AGENTS.md), ALPHA CODE Desktop
  lives in a separate repository.

## Diagnostics Commands

Before opening an issue, these built-in commands help isolate common problems:

```sh
alpha --version
alpha provider-doctor <provider> --tier offline
alpha vision status --json
alpha mcp list
```
