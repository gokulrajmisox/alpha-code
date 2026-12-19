# Changelog

All notable releases recorded in [`changelog/`](changelog/README.md) are indexed here.
Canonical per-version release entries live as structured JSON files (`changelog/v<version>.json`),
with the newest-first manifest in [`changelog/index.json`](changelog/index.json).

> **Provenance note:** Release dates and entries below are taken verbatim from `changelog/`
> in this repository snapshot. No Git tags or commit history are present on disk.

## Unreleased (Repository Transformation Snapshot)

- Added root dual-license files (`LICENSE-MIT`, `LICENSE-APACHE`), `NOTICE`, `THIRD_PARTY_LICENSES.md`, and `docs/LICENSE_COMPATIBILITY.md` preserving existing MIT declarations on pre-existing/vendored components.
- Added root community & governance docs (`CODE_OF_CONDUCT.md`, `SECURITY.md`, `SUPPORT.md`, `AUTHORS.md`, `CONTRIBUTORS.md`, `ROADMAP.md`, `CHANGELOG.md`).
- Added GitHub issue forms, PR template, `CODEOWNERS`, label taxonomy (`.github/labels.yml`), and `.github/workflows/security-audit.yml`.
- Added structured technical docs in `docs/` with Mermaid diagrams and original brand identity SVG assets in `assets/brand/`.

## [1.10.0] - 2026-12-17 — Live API costs, clearer errors and faster sessions

### Highlights

- Paste your first prompt as soon as ALPHA CODE opens, even while the terminal is detecting colors or reconnecting to the server
- Long conversations open faster and stay responsive as workers report progress, even with large pinned plans and tool results
- Hosted updates let active turns finish before reloading, so a reload from another client won’t resubmit your prompt or repeat a tool call

### Visual & UI

- The status line keeps the sign-in method, provider and model that handled your request together, even in a narrow terminal
- The Account router marks the active credential each time a hosted turn switches accounts, including switches to a metered API key
- Hosted API-key turns show live costs based on the model that answered instead of staying at $0.0000
- A `~` marks the estimated cost of streaming output between provider usage reports
- The Account router can estimate how much is left under an OpenAI project key’s monthly spending cap if you opt in
- `/usage` shows reported ChatGPT credits separately from included usage and banked resets
- Elapsed time stays visible when a long tool description fills the status line
- The turn footer shows total time across automatic follow-ups and counts how many pokes it took
- Failed background builds show the compiler error or failing test instead of just the final exit message
- Reading a log or source file that mentions an error no longer marks the read itself as failed
- Searches that exit quietly with code 1 now explain when there were no matches
- Batch totals and error-copy shortcuts now agree with the outcome of each command
- When an edit or scheduled task fails because a field is null, the error identifies the field and the affected edit when known
- Cache miss notices show whether the request reused its WebSocket connection and what changed in the prompt or tools

### Improvements

- On Unix, compatible sessions share MCP tool discovery and can reuse the same stateless helper instead of launching one copy per session
- Mid-turn messages and background task completions reach the agent sooner without repeated checks while idle
- After a network change, hosted sessions check for a working connection right away and still let you cancel a pending retry
- Hosted replays open straight to the saved transcript and recover earlier turns and tool results across context compaction
- Hosted sessions wait for the gateway to recover before submitting a new prompt and restore your unsent draft if the connection stays down
- Mobile sync can save a fresh conversation while another upload is stalled, resume interrupted transfers and skip empty desktop sessions
- Mobile clients receive the active desktop session, cached account limits, worker name and local window positions on niri
- Mobile notifications lead with the session name and elapsed time, followed by the todo count, your actual prompt and the reply
- ALPHA CODE now guides agents to use AgentGrep for code searches and Code Mode to filter large results before adding them to the conversation
- If one part of a request is declined, ALPHA CODE can continue the permitted work once without replaying the original prompt

### Fixes

- API costs account for late cache details and output-only usage reports without counting a request twice or recording estimates as spending
- Rejoining a busy hosted session restores its active account, and a saved provider without a pinned login no longer forces OAuth over an API key
- Delegated model reports stay with their coordinator instead of appearing in another session
- The model list refreshes promptly after sign-in, even if several provider updates arrive together
- Routine context checkpoints no longer report an overflow, and streamed tool results no longer undo a completed checkpoint
- Checking the status or output of an unconfirmed background task reports the uncertainty without ending the hosted turn or rerunning the command
- Persistent deadlines no longer restart on tool calls, worker messages or compaction, and stopping a turn prevents another automatic follow-up
- Code Mode collects outstanding tool results even when a promise finishes early, and unsupported hosted worker options no longer leave empty lanes
- Failed hosted prompts and their errors stay in submission order, and the onboarding timeline opens only the selected session
- New mobile execution sessions can be reopened immediately, even before their first message
- Private servers keep their original owner across reconnects and reloads, and Unix companions shut down when their socket disappears
- Background updates no longer interrupt the Unix API bridge, and the TypeScript SDK releases streams and timers if a send fails

## [1.0.0] - 2026-11-17 — Swarms, Cloud, and a lighter terminal

- Reworked swarms plan jobs in phases and parallel lanes, automatically start workers as dependencies finish, and show the whole team's progress in one pinned view
- alpha Cloud officially launches: move a session or coordinated swarm to a VM with /cloud, keep working after disconnecting, and bring the conversation and repository back with /local
- A lighter terminal with lower CPU usage, fewer background wakeups, faster transcript rendering, and less rendered-text memory

Full structured entry: [`changelog/v1.0.0.json`](changelog/v1.0.0.json).

## Version Index (`changelog/index.json`)

Total recorded releases: **110** (`v0.34.0` on `2026-07-02` through `v1.10.0` on `2026-12-17`).

| Version | Date | Structured Notes |
| --- | --- | --- |
| `1.10.0` | `2026-12-17` | [`changelog/v1.10.0.json`](changelog/v1.10.0.json) |
| `1.9.0` | `2026-12-15` | [`changelog/v1.9.0.json`](changelog/v1.9.0.json) |
| `1.8.0` | `2026-12-14` | [`changelog/v1.8.0.json`](changelog/v1.8.0.json) |
| `1.7.0` | `2026-12-12` | [`changelog/v1.7.0.json`](changelog/v1.7.0.json) |
| `1.6.1` | `2026-12-11` | [`changelog/v1.6.1.json`](changelog/v1.6.1.json) |
| `1.6.0` | `2026-12-10` | [`changelog/v1.6.0.json`](changelog/v1.6.0.json) |
| `1.5.0` | `2026-12-07` | [`changelog/v1.5.0.json`](changelog/v1.5.0.json) |
| `1.4.1` | `2026-12-03` | [`changelog/v1.4.1.json`](changelog/v1.4.1.json) |
| `1.4.0` | `2026-12-01` | [`changelog/v1.4.0.json`](changelog/v1.4.0.json) |
| `1.3.0` | `2026-12-01` | [`changelog/v1.3.0.json`](changelog/v1.3.0.json) |
| `1.1.0` | `2026-11-22` | [`changelog/v1.1.0.json`](changelog/v1.1.0.json) |
| `1.0.3` | `2026-11-22` | [`changelog/v1.0.3.json`](changelog/v1.0.3.json) |
| `1.0.1` | `2026-11-18` | [`changelog/v1.0.1.json`](changelog/v1.0.1.json) |
| `1.0.0` | `2026-11-17` | [`changelog/v1.0.0.json`](changelog/v1.0.0.json) |
| `0.99.1` | `2026-10-22` | [`changelog/v0.99.1.json`](changelog/v0.99.1.json) |
| `0.99.0` | `2026-10-18` | [`changelog/v0.99.0.json`](changelog/v0.99.0.json) |
| `0.98.1` | `2026-10-14` | [`changelog/v0.98.1.json`](changelog/v0.98.1.json) |
| `0.97.0` | `2026-10-14` | [`changelog/v0.97.0.json`](changelog/v0.97.0.json) |
| `0.96.0` | `2026-10-13` | [`changelog/v0.96.0.json`](changelog/v0.96.0.json) |
| `0.95.0` | `2026-10-11` | [`changelog/v0.95.0.json`](changelog/v0.95.0.json) |
| `0.94.0` | `2026-10-10` | [`changelog/v0.94.0.json`](changelog/v0.94.0.json) |
| `0.93.0` | `2026-10-09` | [`changelog/v0.93.0.json`](changelog/v0.93.0.json) |
| `0.92.0` | `2026-10-06` | [`changelog/v0.92.0.json`](changelog/v0.92.0.json) |
| `0.91.0` | `2026-10-05` | [`changelog/v0.91.0.json`](changelog/v0.91.0.json) |
| `0.90.1` | `2026-10-04` | [`changelog/v0.90.1.json`](changelog/v0.90.1.json) |
| `0.90.0` | `2026-10-01` | [`changelog/v0.90.0.json`](changelog/v0.90.0.json) |
| `0.89.3` | `2026-09-29` | [`changelog/v0.89.3.json`](changelog/v0.89.3.json) |
| `0.89.2` | `2026-09-29` | [`changelog/v0.89.2.json`](changelog/v0.89.2.json) |
| `0.89.1` | `2026-09-29` | [`changelog/v0.89.1.json`](changelog/v0.89.1.json) |
| `0.89.0` | `2026-09-27` | [`changelog/v0.89.0.json`](changelog/v0.89.0.json) |
| `0.88.0` | `2026-09-23` | [`changelog/v0.88.0.json`](changelog/v0.88.0.json) |
| `0.87.1` | `2026-09-22` | [`changelog/v0.87.1.json`](changelog/v0.87.1.json) |
| `0.87.0` | `2026-09-22` | [`changelog/v0.87.0.json`](changelog/v0.87.0.json) |
| `0.86.0` | `2026-09-20` | [`changelog/v0.86.0.json`](changelog/v0.86.0.json) |
| `0.85.0` | `2026-09-18` | [`changelog/v0.85.0.json`](changelog/v0.85.0.json) |
| `0.84.0` | `2026-09-06` | [`changelog/v0.84.0.json`](changelog/v0.84.0.json) |
| `0.83.0` | `2026-09-06` | [`changelog/v0.83.0.json`](changelog/v0.83.0.json) |
| `0.82.0` | `2026-09-06` | [`changelog/v0.82.0.json`](changelog/v0.82.0.json) |
| `0.81.7` | `2026-09-04` | [`changelog/v0.81.7.json`](changelog/v0.81.7.json) |
| `0.81.6` | `2026-09-03` | [`changelog/v0.81.6.json`](changelog/v0.81.6.json) |
| `0.81.5` | `2026-09-03` | [`changelog/v0.81.5.json`](changelog/v0.81.5.json) |
| `0.81.4` | `2026-08-30` | [`changelog/v0.81.4.json`](changelog/v0.81.4.json) |
| `0.81.3` | `2026-08-29` | [`changelog/v0.81.3.json`](changelog/v0.81.3.json) |
| `0.81.2` | `2026-08-28` | [`changelog/v0.81.2.json`](changelog/v0.81.2.json) |
| `0.81.1` | `2026-08-25` | [`changelog/v0.81.1.json`](changelog/v0.81.1.json) |
| `0.81.0` | `2026-08-25` | [`changelog/v0.81.0.json`](changelog/v0.81.0.json) |
| `0.80.1` | `2026-08-25` | [`changelog/v0.80.1.json`](changelog/v0.80.1.json) |
| `0.80.0` | `2026-08-24` | [`changelog/v0.80.0.json`](changelog/v0.80.0.json) |
| `0.79.1` | `2026-08-21` | [`changelog/v0.79.1.json`](changelog/v0.79.1.json) |
| `0.79.0` | `2026-08-21` | [`changelog/v0.79.0.json`](changelog/v0.79.0.json) |
| `0.78.1` | `2026-08-19` | [`changelog/v0.78.1.json`](changelog/v0.78.1.json) |
| `0.78.0` | `2026-08-18` | [`changelog/v0.78.0.json`](changelog/v0.78.0.json) |
| `0.77.2` | `2026-08-18` | [`changelog/v0.77.2.json`](changelog/v0.77.2.json) |
| `0.77.1` | `2026-08-17` | [`changelog/v0.77.1.json`](changelog/v0.77.1.json) |
| `0.77.0` | `2026-08-17` | [`changelog/v0.77.0.json`](changelog/v0.77.0.json) |
| `0.76.0` | `2026-08-14` | [`changelog/v0.76.0.json`](changelog/v0.76.0.json) |
| `0.75.5` | `2026-08-12` | [`changelog/v0.75.5.json`](changelog/v0.75.5.json) |
| `0.75.4` | `2026-08-12` | [`changelog/v0.75.4.json`](changelog/v0.75.4.json) |
| `0.75.3` | `2026-08-11` | [`changelog/v0.75.3.json`](changelog/v0.75.3.json) |
| `0.75.2` | `2026-08-11` | [`changelog/v0.75.2.json`](changelog/v0.75.2.json) |
| `0.75.1` | `2026-08-11` | [`changelog/v0.75.1.json`](changelog/v0.75.1.json) |
| `0.75.0` | `2026-08-10` | [`changelog/v0.75.0.json`](changelog/v0.75.0.json) |
| `0.74.0` | `2026-08-10` | [`changelog/v0.74.0.json`](changelog/v0.74.0.json) |
| `0.73.0` | `2026-08-09` | [`changelog/v0.73.0.json`](changelog/v0.73.0.json) |
| `0.71.1` | `2026-08-08` | [`changelog/v0.71.1.json`](changelog/v0.71.1.json) |
| `0.71.0` | `2026-08-06` | [`changelog/v0.71.0.json`](changelog/v0.71.0.json) |
| `0.70.1` | `2026-08-06` | [`changelog/v0.70.1.json`](changelog/v0.70.1.json) |
| `0.70.0` | `2026-08-06` | [`changelog/v0.70.0.json`](changelog/v0.70.0.json) |
| `0.69.0` | `2026-08-06` | [`changelog/v0.69.0.json`](changelog/v0.69.0.json) |
| `0.68.0` | `2026-08-05` | [`changelog/v0.68.0.json`](changelog/v0.68.0.json) |
| `0.67.1` | `2026-08-03` | [`changelog/v0.67.1.json`](changelog/v0.67.1.json) |
| `0.67.0` | `2026-08-03` | [`changelog/v0.67.0.json`](changelog/v0.67.0.json) |
| `0.66.0` | `2026-08-03` | [`changelog/v0.66.0.json`](changelog/v0.66.0.json) |
| `0.64.2` | `2026-07-30` | [`changelog/v0.64.2.json`](changelog/v0.64.2.json) |
| `0.64.1` | `2026-07-30` | [`changelog/v0.64.1.json`](changelog/v0.64.1.json) |
| `0.64.0` | `2026-07-30` | [`changelog/v0.64.0.json`](changelog/v0.64.0.json) |
| `0.61.1` | `2026-07-28` | [`changelog/v0.61.1.json`](changelog/v0.61.1.json) |
| `0.61.0` | `2026-07-27` | [`changelog/v0.61.0.json`](changelog/v0.61.0.json) |
| `0.60.0` | `2026-07-26` | [`changelog/v0.60.0.json`](changelog/v0.60.0.json) |
| `0.59.0` | `2026-07-25` | [`changelog/v0.59.0.json`](changelog/v0.59.0.json) |
| `0.58.0` | `2026-07-25` | [`changelog/v0.58.0.json`](changelog/v0.58.0.json) |
| `0.57.0` | `2026-07-24` | [`changelog/v0.57.0.json`](changelog/v0.57.0.json) |
| `0.56.0` | `2026-07-24` | [`changelog/v0.56.0.json`](changelog/v0.56.0.json) |
| `0.55.0` | `2026-07-22` | [`changelog/v0.55.0.json`](changelog/v0.55.0.json) |
| `0.54.4` | `2026-07-20` | [`changelog/v0.54.4.json`](changelog/v0.54.4.json) |
| `0.54.3` | `2026-07-20` | [`changelog/v0.54.3.json`](changelog/v0.54.3.json) |
| `0.54.2` | `2026-07-20` | [`changelog/v0.54.2.json`](changelog/v0.54.2.json) |
| `0.54.1` | `2026-07-20` | [`changelog/v0.54.1.json`](changelog/v0.54.1.json) |
| `0.54.0` | `2026-07-20` | [`changelog/v0.54.0.json`](changelog/v0.54.0.json) |
| `0.53.0` | `2026-07-19` | [`changelog/v0.53.0.json`](changelog/v0.53.0.json) |
| `0.52.0` | `2026-07-19` | [`changelog/v0.52.0.json`](changelog/v0.52.0.json) |
| `0.51.1` | `2026-07-18` | [`changelog/v0.51.1.json`](changelog/v0.51.1.json) |
| `0.50.0` | `2026-07-17` | [`changelog/v0.50.0.json`](changelog/v0.50.0.json) |
| `0.49.0` | `2026-07-16` | [`changelog/v0.49.0.json`](changelog/v0.49.0.json) |
| `0.48.0` | `2026-07-15` | [`changelog/v0.48.0.json`](changelog/v0.48.0.json) |
| `0.47.0` | `2026-07-14` | [`changelog/v0.47.0.json`](changelog/v0.47.0.json) |
| `0.46.0` | `2026-07-13` | [`changelog/v0.46.0.json`](changelog/v0.46.0.json) |
| `0.45.0` | `2026-07-13` | [`changelog/v0.45.0.json`](changelog/v0.45.0.json) |
| `0.44.0` | `2026-07-12` | [`changelog/v0.44.0.json`](changelog/v0.44.0.json) |
| `0.43.0` | `2026-07-11` | [`changelog/v0.43.0.json`](changelog/v0.43.0.json) |
| `0.42.0` | `2026-07-11` | [`changelog/v0.42.0.json`](changelog/v0.42.0.json) |
| `0.41.0` | `2026-07-10` | [`changelog/v0.41.0.json`](changelog/v0.41.0.json) |
| `0.40.0` | `2026-07-10` | [`changelog/v0.40.0.json`](changelog/v0.40.0.json) |
| `0.39.0` | `2026-07-09` | [`changelog/v0.39.0.json`](changelog/v0.39.0.json) |
| `0.38.0` | `2026-07-09` | [`changelog/v0.38.0.json`](changelog/v0.38.0.json) |
| `0.37.0` | `2026-07-07` | [`changelog/v0.37.0.json`](changelog/v0.37.0.json) |
| `0.36.0` | `2026-07-05` | [`changelog/v0.36.0.json`](changelog/v0.36.0.json) |
| `0.35.1` | `2026-07-04` | [`changelog/v0.35.1.json`](changelog/v0.35.1.json) |
| `0.35.0` | `2026-07-04` | [`changelog/v0.35.0.json`](changelog/v0.35.0.json) |
| `0.34.0` | `2026-07-02` | [`changelog/v0.34.0.json`](changelog/v0.34.0.json) |
