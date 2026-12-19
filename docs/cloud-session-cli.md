# Cloud session CLI

These commands operate on sessions migrated with `alpha cloud move` or `/cloud`.
They use the session's recorded cloud host rather than silently starting a new
local copy. Sign in to the same ALPHA CODE account on the CLI and mobile app.

## Before your first move

`/cloud` with no host targets the ALPHA CODE Cloud machine that comes with a paid
ALPHA CODE plan, so it needs a ALPHA CODE account:

1. Sign in or create an account: `/login alpha` in the TUI, or
   `alpha account login` in a shell. Both open a browser approval page.
2. Choose a plan that includes ALPHA CODE Cloud at <https://alpha-code.dev/pricing>.
3. Run `/cloud`.

Signed out, `/cloud` shows these steps and queues nothing. An expired sign-in
or an account without a paid plan gets the matching step instead of a generic
failure. To use your own machine, pass an SSH alias (`/cloud <ssh-alias>`,
`--host`, or `ALPHA_CLOUD_HOST`): that path needs no ALPHA CODE account.

```bash
# Keep the original conversation local and migrate a separate child.
alpha cloud fork --session <local-session> --prompt "Continue this task"

# Start a detached turn on a session that already lives on cloud.
alpha cloud send --session <cloud-session> "Run the tests and fix failures"

# Inspect progress or wait for the detached turn to finish.
alpha cloud status --session <cloud-session> --json
alpha cloud wait --session <cloud-session> --timeout 300 --json
alpha cloud logs --session <cloud-session> --lines 100

# Diagnose the cloud path and review recent handoff failures.
alpha cloud doctor --json
alpha cloud problems --limit 5 --json
```

`wait` exits with code 2 when its timeout expires. A timeout does not cancel the
remote turn. Transport and inspection errors are failures, not a successful idle
result. A failed remote turn also makes `wait` exit unsuccessfully. Detached
turns require an inactive session: an already-active daemon agent is rejected
rather than allowing two processes to write the same conversation. The active
owner must release the session before a detached turn can start. Detached
execution requires a Unix cloud host. `doctor` is read-only: it must not
provision or wake a sleeping managed
machine merely to inspect its health. Skipped checks are reported explicitly.

In the TUI, `/mobile` migrates the session and its swarm to the managed ALPHA CODE
Cloud host, then requests a push notification targeting that session. If the
session is already on cloud, it requests only the notification. Tap the push in
the mobile app to open the conversation. A push failure does not undo a completed
migration, and `/mobile cancel` only cancels a queued handoff.

The hidden `inspect` and `run-detached` subcommands are the remote protocol used
by the public lifecycle commands. They are not a bypass for migration ownership
or session concurrency checks.
