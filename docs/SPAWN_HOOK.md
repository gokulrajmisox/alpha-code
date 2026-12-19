# Spawn Hook: External Control of Headed Session Spawns

alpha opens new terminal windows in several flows: swarm agent spawning
(`swarm spawn` with `spawn_mode=visible`), resume-in-new-terminal, self-dev
sessions, restart restores, and jade relay launches. By default alpha detects
an installed terminal emulator (kitty, wezterm, alacritty, gnome-terminal, ...)
and opens a new OS window.

The **spawn hook** lets an external program take over this spawn so it can
decide *where and how* the session appears: a tmux pane, a kitty tab, a zellij
pane, a tab in a wrapper app like herd, a specific monitor/workspace, etc.

## Configuration

```toml
# ~/.alpha/config.toml
[terminal]
spawn_hook = "tmux new-window"
```

Or per-environment:

```bash
export ALPHA_SPAWN_HOOK="tmux new-window"
# An empty value disables a config-file hook:
export ALPHA_SPAWN_HOOK=
```

Env always wins over the config file.

## Contract

When a headed spawn happens and a hook is configured, alpha runs:

```
<spawn_hook> <alpha-binary> <args...>
```

- The hook command is parsed shell-style (quotes and backslash escapes work),
  but it is executed directly, not through a shell.
- The alpha binary and its full argument list are appended as extra argv
  entries (the familiar `$TERMINAL -e <cmd>` convention).
- The hook's working directory is the session working directory.
- The hook process is detached; alpha does not wait for it.
- If the hook fails to start (binary missing, parse error), alpha logs a
  warning and falls back to its built-in terminal detection.

### Metadata environment

The hook (and any terminal spawned by the built-in fallback) receives:

| Variable | Meaning |
| --- | --- |
| `ALPHA_SPAWN_KIND` | Why the spawn happened: `swarm-agent`, `resume`, `selfdev`, `restart`, `jade-relay` |
| `ALPHA_SPAWN_SESSION_ID` | The alpha session the window will run |
| `ALPHA_SPAWN_TITLE` | Suggested window/tab title (includes session icon + name) |
| `ALPHA_SPAWN_CWD` | Session working directory |
| `ALPHA_SPAWN_PROGRAM` | Path of the alpha binary to execute |
| `ALPHA_SPAWN_COMMAND` | Full command line, shell-escaped, for hooks that take one shell string |
| `ALPHA_SPAWN_SWARM_ID` | (swarm spawns) The swarm the agent joins |
| `ALPHA_SPAWN_COORDINATOR_SESSION_ID` | (swarm spawns) The coordinator session that requested the spawn |
| `ALPHA_FRESH_SPAWN` | `1` when the spawn is a fresh window handoff |

When a spawn carries explicit local runtime context (`ALPHA_HOME`,
`ALPHA_RUNTIME_DIR`, `ALPHA_SOCKET`, or the other allowlisted runtime
variables), the appended argv is a runtime-aware invocation, not just the bare
alpha program: on Unix it begins with `env`, clears inherited API-socket and
auto-update overrides when they were not explicitly supplied, applies the
allowlisted values, then executes alpha and its original arguments. This is
necessary for remote-control hooks such as kitty, where the hook process's
environment is not inherited by a child launched by the already-running kitty
server. Hooks must forward and execute all appended argv entries unchanged.
For example:

```bash
kitty @ --to unix:/tmp/kitty.sock launch --type=tab -- "$@"
```

On Windows the appended argv stays the plain `<alpha-binary> <args...>`
sequence; the runtime context reaches the hook through its process
environment (`ALPHA_*` variables) instead.

With no explicit runtime context, argv remains the historical
`<alpha-binary> <args...>` sequence. `ALPHA_SPAWN_COMMAND` describes the full
runtime-aware command as a shell-escaped string for hooks that accept one
command string.

### Client terminal environment (multi-terminal routing)

The alpha server process is long-lived: it captures terminal-identifying env
vars (`ZELLIJ_SESSION_NAME`, `TMUX`, `DISPLAY`, `KITTY_WINDOW_ID`, ...) once at
startup. When you later open a *new* terminal/tmux/zellij session and connect a
client to the same server, the server's copies are stale, so a spawn hook run by
the server would otherwise target the *old* terminal.

To fix this (see issue #405), each connecting client snapshots its own
terminal-identifying env and sends it to the server. When a spawn hook runs, the
server re-exports the requesting client's values so the hook follows the
terminal the user is actually attached to:

- The native variable (e.g. `ZELLIJ_SESSION_NAME`) is overridden with the
  client's value, so hooks that read it directly target the right session.
- A `ALPHA_CLIENT_<NAME>` alias (e.g. `ALPHA_CLIENT_ZELLIJ_SESSION_NAME`,
  `ALPHA_CLIENT_TMUX`, `ALPHA_CLIENT_DISPLAY`) is also exported so a hook can
  explicitly distinguish the client's terminal from the server's.

Covered keys include the terminal multiplexers (zellij, tmux, screen), terminal
emulators (kitty, wezterm, ghostty, alacritty, iTerm, Windows Terminal,
handterm), and the display server (`DISPLAY`, `WAYLAND_DISPLAY`). Only vars that
the client actually has set are forwarded.

## Examples

When alpha detects that the requesting client is inside tmux, its built-in
launcher automatically opens headed spawns in a right-side pane targeted at the
requesting `TMUX_PANE`. This covers `/split`, `/fork`, resume-in-new-terminal,
self-dev, and visible agent spawns. `ALPHA_TERMINAL` can explicitly choose a
terminal emulator instead, and a configured `spawn_hook` still takes complete
precedence.

### tmux: one window per agent

```toml
[terminal]
spawn_hook = "tmux new-window"
```

Use a hook when you want to override the automatic pane behavior. For example,
`tmux new-window <alpha> --resume ses_x` runs the command in a new window of
the current tmux server. To explicitly preserve the right-side pane behavior:

```toml
[terminal]
spawn_hook = "tmux split-window -h"
```

### kitty: one tab per agent (remote control)

```toml
[terminal]
spawn_hook = "kitty @ --to unix:/tmp/kitty.sock launch --type=tab --"
```

### Custom router script

For full control (placement, titles, swarm vs resume routing), point the hook
at a script:

```toml
[terminal]
spawn_hook = "~/bin/alpha-spawn-router"
```

```bash
#!/usr/bin/env bash
# ~/bin/alpha-spawn-router
# argv: the alpha command to run ("$@"). Env: ALPHA_SPAWN_* metadata.

case "$ALPHA_SPAWN_KIND" in
  swarm-agent)
    # Swarm workers as tmux panes in a window named after the swarm.
    tmux new-window -n "swarm:${ALPHA_SPAWN_SWARM_ID:0:8}" "$@" 2>/dev/null \
      || tmux split-window "$@"
    ;;
  *)
    # Everything else as a normal terminal window.
    kitty --title "$ALPHA_SPAWN_TITLE" -e "$@" &
    ;;
esac
```

A hook that exits non-zero after launching nothing will NOT trigger the
built-in fallback (alpha only falls back when the hook process cannot be
started), so a router script should handle its own fallback like the example
above.

### Single-shell-string consumers

Some launchers want one shell command string instead of argv. Use
`$ALPHA_SPAWN_COMMAND`:

```bash
#!/usr/bin/env bash
zellij action new-pane -- bash -lc "$ALPHA_SPAWN_COMMAND"
```

## Programmatic discovery

Programs that wrap alpha (e.g. herd-style session managers) can set
`ALPHA_SPAWN_HOOK` in the environment of the `alpha` server process they
launch. Every headed spawn the server performs, including swarm agents
requested by coordinators over the socket protocol, will then route through
the wrapper's hook.

## Focus hook

When alpha wants to bring an existing session window to the foreground (e.g.
after launching a self-dev window), it normally does a best-effort
wmctrl/xdotool title search on X11. That doesn't work under Wayland or inside
multiplexers, and a wrapper that owns placement should also own focus:

```toml
[terminal]
spawn_hook = "tmux new-window"
focus_hook = "~/bin/alpha-focus"   # env: ALPHA_FOCUS_SESSION_ID, ALPHA_FOCUS_TITLE
```

```bash
#!/usr/bin/env bash
# ~/bin/alpha-focus
tmux select-window -t "$(tmux list-windows -F '#{window_id} #{window_name}' \
  | grep -F "$ALPHA_FOCUS_TITLE" | head -1 | cut -d' ' -f1)"
```

Env override: `ALPHA_FOCUS_HOOK` (empty value disables a config-file hook).
If the hook fails to start, alpha falls back to the built-in focus path.
