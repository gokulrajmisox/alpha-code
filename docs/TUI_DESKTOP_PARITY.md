# ALPHA CODE: Complete TUI → Desktop Feature Parity

> Last updated: 2026-12-21  
> Architecture: **One Shared Engine (`alpha serve`)**, two native frontends (**Alpha Code TUI** & **Alpha Code Desktop**).

---

## 1. Unified Architecture

```text
Alpha Code Desktop (Tauri 2 + React 19 + TypeScript) ──┐
                                                       ├──► alpha serve (NDJSON over Named Pipe / Unix Socket)
Alpha Code TUI (ratatui + crossterm) ──────────────────┘         │
                                                                 ├──► 39+ Model Providers (Antigravity ACP, Claude,
                                                                 │    OpenAI/Codex, Gemini, Copilot, Cursor, Bedrock,
                                                                 │    Azure, OpenRouter, Groq, Hugging Face, DeepSeek,
                                                                 │    Mistral, Ollama, LM Studio, xAI, Z.AI, Custom)
                                                                 ├──► Shared Tool Registry + Live MCP Servers
                                                                 ├──► Shared Skills (`~/.alpha/skills`, `.alpha/skills`,
                                                                 │    `.agents/skills`, `.claude/skills`)
                                                                 ├──► Shared Multi-Agent Swarm, Subagents, Review, Judge
                                                                 ├──► Shared Sessions (`~/.alpha/sessions/`), Todos, Memory
                                                                 ├──► Shared Config (`~/.alpha/config.toml`) & `mcp.json`
                                                                 └──► Desktop Extensions (ALPHA VISION, Local Ollama
                                                                      Computer-Use, Voice/Jarvis, OpenCode ACP)
```

### Transport & Windows Build Constraint
- Discovery reads `<ALPHA_HOME>/servers.json` and connects via `crates/alpha-transport/src/windows.rs` pipe formula: `\\.\pipe\<sanitized-stem>-<sha256(lowercase-forward-slash-path)[..16]>` (Unix domain socket on macOS/Linux).
- `desktop/src-tauri` speaks `crates/alpha-protocol` NDJSON directly using `tokio` named pipes (`#![forbid(unsafe_code)]`) without linking `alpha-app-core` or `alpha-base`, avoiding Windows GNU LLVM `ld.lld` symbol overflow (> 65,535 exports).
- When `alpha serve` is offline, Desktop automatically offers/runs `alpha serve` (via `ensure_daemon_running`) and falls back transparently to its local `ExecutionManager` if no compiled `alpha` binary exists, displaying the honest runtime mode (`Shared Daemon` vs `Direct`).

---

## 2. Feature Parity Matrix

| Feature Area | TUI Implementation | Desktop Before | Desktop Migration Target | Status |
|---|---|---|---|---|
| **Chat & Streaming** | `Request::Message` → `text_delta`, `text_done`, `text_replace`, `reasoning_delta`, `reasoning_done`, `turn_started`, `turn_stopped`, `done` | Separate `ExecutionManager` loop (SQLite only) | Full `daemon_session.rs` client wired to `alpha://daemon-session-event` + Direct fallback | Implemented & Verified |
| **Model Providers (39+)** | `get_model_catalog`, `refresh_models`, Antigravity ACP, OAuth, local, custom | 14 hardcoded built-ins + custom JSON | Live daemon `get_model_catalog` merged into `ModelSelector.tsx` | Implemented & Verified |
| **Model Switching & Routing** | `set_model`, `set_route`, `cycle_model`, `set_reasoning_effort`, `set_service_tier`, `set_transport`, `set_context_cap` | Model ID only | Full model/effort/speed/context-cap controls in `DaemonChatView`, `SessionInspector`, and `ModelSelector` | Implemented & Verified |
| **Agent Orchestration** | `swarm_status`, `swarm_plan`, `swarm_plan_proposal`, `comm_*`, `run_subagent`, `set_agent_model`, `set_subagent_model`, `autoreview`, `autojudge`, `review`, `judge` | Partial `daemon_client.rs` (`comm_list`, `comm_stop`, `comm_task_control`) + local profiles | Full swarm/subagent control, spawn, role assign, plan approve/reject, per-role routing in `SessionInspector` | Implemented & Verified |
| **Tool Execution** | `list_tools`, `configure_tools`, `tool_start`, `tool_input`, `tool_exec`, `tool_done`, `background_tool`, `stdin_response`, `tool_result` | 7 local tools (`execution_tools.rs`), no backgrounding or stdin | Live tool cards, expand args/output, per-tool toggle, `Alt+B` backgrounding, inline stdin | Implemented & Verified |
| **MCP Integrations** | `mcp.json` (`servers`), `mcp_ready`, `mcp_status`, live discovered MCP tools | `mcp.json` CRUD only (no live status/tool list) | Live `mcp_ready`/`mcp_status` + MCP tool enable/disable in Inspector & Settings | Implemented & Verified |
| **Skills & Slash Commands** | `SkillRegistry` + 70+ slash commands (`commands_dispatch.rs`, `input_help.rs`) | None (no `/` autocomplete, no skills UI) | `slash_commands.rs` + `tui_parity.rs` + `SlashAutocomplete` + `CommandPalette` + Skills Manager | Implemented & Verified |
| **Vision & Multimodal** | Base64 `(mime, data)` `images` on `message`/`soft_interrupt`, `side_pane_images`, `generated_image`, vision tools | ALPHA VISION + local Ollama `qwen3-vl:2b`/`qwen3.5:2b` + screenshot | Multi-image daemon attachments + inline side-pane/generated images + retained ALPHA VISION | Implemented & Verified |
| **Voice & Jarvis** | `/voice`, `/jarvis`, `/dictate`, `voice_activity`, `transcript` | `voice_engine.rs` + `jarvis_session.rs` + `JarvisCircle` | Retained Desktop Voice/Jarvis + wired `/voice`/`/jarvis`/`/dictate` slash commands | Implemented & Verified |
| **Files, Git & Shell** | Workspace tools, `/git`, `/diff`, `/commit`, `/merge`, `!cmd` (`input_shell`) | Read-only file browser + `run_workspace_command` | Create/Edit/Delete files (boundary-guarded), Git Diff viewer + Stage/Commit, `!cmd` via daemon `input_shell` | Implemented & Verified |
| **Sessions & History** | `~/.alpha/sessions/*.json`, `subscribe`, `resume_session`, `clear`, `rewind`, `rewind_undo`, `rename_session`, `set_session_saved`, `split`, `transfer`, `resume_all_sessions`, `peer_user_message` | Isolated SQLite `conversations` | Unified sidebar (live + `~/.alpha/sessions/` + local), rename/bookmark/fork/transfer/rewind/undo/live TUI↔Desktop sync | Implemented & Verified |
| **Memory & Context** | `set_feature(Memory)`, `trigger_memory_extraction`, `compact`, `set_compaction_mode`, `get_compacted_history`, `runtime_command(context/cache/memory)`, KV cache stats/TTL | `alpha-memory` SQLite + `MemoryPage` | Daemon `context`/KV cache (`5m`/`1h`)/`compact`/memory extraction + retained `MemoryPage` | Implemented & Verified |
| **Permissions & Approvals** | Tool profiles/disabled tools, `swarm_plan_proposal`, `stdin_request`, `FG-P001`–`FG-P008` | `AgentGate` + Desktop permission profiles | Retained baseline deny checks (`resolve_safe_workspace_target`) + plan approve/reject, stdin prompt, tool toggles | Implemented & Verified |
| **Configuration (`config.toml`)** | `~/.alpha/config.toml` + `config init`/`edit` | Separate `desktop-settings.json` | Live BOM-safe comment-preserving atomic `~/.alpha/config.toml` sync + secret-free Import/Export | Implemented & Verified |
| **Streaming, Queue & Cancel** | `soft_interrupt` (`urgent`, `client_id`), `cancel_soft_interrupts`, `cancel`, `soft_interrupt_queue` | Single `cancel_execution`, no follow-up queue | Live follow-up queueing while streaming + clear queue + Stop (`cancel`) | Implemented & Verified |
| **Accounts, Usage & Auth** | `account_usage`, `switch_anthropic_account`, `switch_openai_account`, `notify_auth_changed`, `/login`, `/auth`, `/usage`, `/hosted` | Write-only API keys | Live OAuth usage windows, official CLI/OAuth login launcher, `notify_auth_changed` on key save/remove | Implemented & Verified |
| **Error Handling & Recovery** | `error`, `turn_stopped`, `provider_guardrail`, `retry_rollback`, `/fix`, `/continue`, `/reload` | `ExecutionManager` terminal states + startup reconciliation | Structured error cards, `Retry`/`/fix`/`/reload` + `connection_closed` handling | Implemented & Verified |

---

## 3. Complete TUI Slash Command Mapping

| Category | Command(s) | Execution Path | Desktop Equivalent |
|---|---|---|---|
| **Conversation & Flow** | `/clear` | `Request::Clear` | Clear active daemon session |
| | `/rewind [N\|undo]` | `Request::Rewind` / `RewindUndo` | Message action bar + Undo Rewind banner |
| | `/compact [mode <reactive\|proactive\|semantic>]` | `Request::Compact` / `SetCompactionMode` | ChatHeader Compact button & Settings |
| | `/fix` | Agent recovery workflow prompt | Slash command / Command Palette |
| | `/cancel`, `/stop` | `Request::Cancel` | Stop button in Composer |
| | `/fork [prompt]`, `/split [prompt]` | `Request::Split` (+ optional `Message`) | Fork action in ChatHeader / Sidebar |
| | `/btw <question>` | `Request::Split` + `Message` | Side-question fork in new session |
| | `/transfer` | `Request::Transfer` | Transfer action in ChatHeader / Sidebar |
| | `/rename <title\|--clear>` | `Request::RenameSession` | Sidebar / Header inline rename |
| | `/save [label]`, `/unsave` | `Request::SetSessionSaved` | Bookmark button in Sidebar / Header |
| | `/resume`, `/sessions`, `/active` | `daemon_list_sessions` | Opens/focuses unified Sessions sidebar |
| | `/continue`, `/resumeall`, `/resume-all` | `Request::ResumeAllSessions` | Resume interrupted daemon sessions |
| | `/catchup`, `/back` | Session switcher filter | Jumps to recently completed/previous session |
| **Models & Routing** | `/model [name\|@provider]` | `SetModel` / `GetModelCatalog` | Opens/updates `ModelSelector` |
| | `/refresh-model-list` | `Request::RefreshModels` | Refresh button in `ModelSelector` |
| | `/effort [level]` | `Request::SetReasoningEffort` | Effort selector in `ModelSelector` / Header |
| | `/fast [on\|off\|ultra\|status\|default ...]` | `Request::SetServiceTier` / `runtime_command(fast)` | Speed pill in `ModelSelector` / Header |
| | `/transport [auto\|https\|websocket]` | `Request::SetTransport` / `runtime_command(transport)` | Settings / slash command |
| | `/provider-test-coverage [p] [m]`, `/model-status` | `runtime_command(provider_test_coverage)` | Rendered result card |
| **Agents & Swarm** | `/agents [default\|global] [role]` | `runtime_command(agents)` / `SetAgentModel` | Inspector Swarm tab & Agents page |
| | `/subagent <prompt>` | `Request::RunSubagent` / `runtime_command(subagent)` | Spawn subagent card |
| | `/subagent-model [name\|inherit]` | `Request::SetSubagentModel` | Inspector Swarm tab |
| | `/swarm [on\|off\|status]` | `SetFeature(Swarm)` / `runtime_command(swarm)` | Toggle + Inspector Swarm tab |
| | `/swarm-prompt` | Edit `.alpha/swarm-prompt.md` or `~/.alpha/swarm-prompt.md` | Opens prompt in Desktop editor/toast |
| | `/autoreview [on\|off\|now\|status]` | `SetFeature(Autoreview)` / `runtime_command(autoreview)` | Settings toggle + slash command |
| | `/autojudge [on\|off\|now\|status]` | `SetFeature(Autojudge)` / `runtime_command(autojudge)` | Settings toggle + slash command |
| | `/review [focus]`, `/judge [focus]` | `runtime_command(review\|judge)` | Spawns reviewer/judge session |
| | `/poke [on\|off\|status]` | `~/.alpha/config.toml` `features.auto_poke` | Settings toggle + slash command |
| **Engineering Workflows** | `/plan [goal]` | TUI plan workflow prompt | Structured plan card |
| | `/git [status]` | `get_workspace_git_diff` | Opens Inspector Diff tab |
| | `/diff` | `get_workspace_git_diff` | Opens Inspector Diff tab |
| | `/commit`, `/commit-push`, `/merge` | TUI git workflow prompts (+ direct Commit UI) | Workspace Git tab & slash command |
| | `/improve [plan\|resume\|status\|stop\|focus]` | TUI autonomous improve workflow prompt | Slash command / Command Palette |
| | `/refactor [plan\|resume\|status\|stop\|focus]` | TUI refactor workflow prompt | Slash command / Command Palette |
| | `/test [target]` | TUI verification orchestrator prompt | Slash command / Workspace Tests tab |
| | `/triage [focus]` | TUI GitHub issue triage prompt | Slash command |
| | `/loop <hours> [task]`, `/overnight` | `runtime_command(overnight)` / workflow | Slash command result card |
| | `!<shell command>` | `Request::InputShell` | Inline shell command result card |
| **Context, Memory & Info** | `/context` | `runtime_command(context)` | Opens Inspector Context tab + card |
| | `/info`, `/id`, `/version`, `/changelog` | `runtime_command(info)` / local metadata | Result card + copy ID |
| | `/cache [stats\|extend\|1h\|5m]` | `runtime_command(cache)` | Inspector Context tab + TTL toggle |
| | `/memory [on\|off\|status\|extract]` | `SetFeature(Memory)` / `TriggerMemoryExtraction` | Inspector Context tab & Memory page |
| | `/todos [on\|off\|pin\|panel\|status]` | `Request::GetTodos` / config toggle | Opens Inspector Todos tab |
| | `/goals`, `/initiatives`, `/productivity`, `/stats`, `/wrapped` | `runtime_command` | Result card |
| | `/skills`, `/<skill-name> [args]` | `list_skills` / `runtime_command(skills)` / `Message { active_skill }` | Autocomplete + Skills Manager |
| **Auth, Usage & System** | `/auth`, `/login [provider]`, `/logout` | `runtime_command(auth\|logout)` / `launch_provider_login` | Settings → Accounts & CLI launcher |
| | `/account [provider]`, `/accounts` | `account_usage` / `switch_*_account` | Settings → Accounts |
| | `/usage [provider]`, `/subscription`, `/hosted`, `/subscribe`, `/reset` | `account_usage` / `runtime_command` | Inspector Usage & Settings → Accounts |
| | `/config [init\|edit]`, `/permissions`, `/mcp`, `/tools` | `get_alpha_config` / `list_tools` / UI navigation | Opens matching Settings / Inspector tab |
| | `/reload`, `/server-reload`, `/restart` | `Request::Reload` / `runtime_command(server_reload)` | Daemon reload control |
| | `/telemetry`, `/premium`, `/remote`, `/ssh`, `/cloud`, `/local`, `/mobile` | `runtime_command` / honest notice | Result card / CLI handoff when SSH/cloud |
| **Voice & Display** | `/jarvis [on\|off\|status]`, `/voice`, `/dictate`, `/dictation` | Desktop `VoiceManager` & `JarvisManager` | Opens ALPHA VISION / toggles Voice |
| | `/theme`, `/alignment`, `/latex`, `/reasoning`, `/thinking`, `/thinking-display`, `/colors`, `/compact-notifications`, `/show-agentgrep-output`, `/tool-call-details` | Sync to `~/.alpha/config.toml` + Desktop theme | Settings → Appearance / Display |
| | `/observe`, `/splitview`, `/split-view` | Inspector tabs | Opens matching Inspector panel |
| | `/help [topic]`, `/commands`, `/keys`, `/keybindings`, `/hotkeys` | `list_slash_commands` | Command Palette + Help card |
| | `/log mark [note]` | Append marker to `~/.alpha/logs/` | Diagnostics log marker |
| **Platform-Specific (Terminal Only)** | `/cls`, `/clear-view`, `/terminal-setup`, `/screenshot-mode`, `/debug-visual`, `/debug-fixture`, `/update-sim`, `/onboarding-preview`, `/onboarding-sim`, `/new-terminal`, `/selfdev`, `/rebuild`, `/record`, `/feedback`, `/support`, `/desktop` | Terminal-only / N/A in GUI | Documented below with Desktop equivalents |

---

## 4. Genuine Platform Limitations & Desktop Equivalents

| TUI Feature | Reason | Desktop Equivalent |
|---|---|---|
| `/cls` / `/clear-view` | Clears ANSI terminal scrollback buffer | Start New Session or collapse timeline cards |
| `/terminal-setup` | Modifies terminal emulator keybindings | Native Tauri shortcuts (`Ctrl+K`, `Ctrl+Shift+Space`, `Alt+B`) |
| `/screenshot-mode`, `/debug-visual`, `/debug-fixture` | Ratatui cell-buffer visual testing utilities | Chromium/WebView2 E2E visual QA scripts |
| tmux right-pane `/fork` splitting | Terminal multiplexer pane API | Concurrent multi-session sidebar + instant switch |
| Direct terminal ANSI LaTeX (`dvipng`) / sixel images | Terminal image protocol | Native browser HTML/SVG/image rendering |
| `$EDITOR` interactive editing (`/config edit`, `/swarm-prompt`) | Requires blocking TTY child | Native in-app Settings, Skills Manager, and Workspace File Editor |

---

## 5. Verification Evidence (2026-12-21)

- **Rust Unit, Parity & Live Daemon Probe Suite** (`cargo test --offline --manifest-path desktop/src-tauri/Cargo.toml --config "build.rustc-wrapper=''" --lib -- --nocapture --skip live_opencode_acp_binary_round_trip_isolated_xdg`):
  - **Result:** `91 passed; 0 failed; 0 ignored; 1 filtered out` in `7.23s` (`RUST_TEST_EXIT=0`).
  - **New parity tests included:**
    - `daemon_session::tests::unwraps_turn_event_envelope_cleanly` — `ok`
    - `daemon_session::tests::session_streaming_tools_runtime_cmd_and_peer_sync` — `ok`
    - `daemon_session::tests::live_host_daemon_probe_if_running` — `ok`:
      `LIVE_DAEMON_PROBE=OK session=session_shark_1797848194998_35ef91f7efca2358 tools=26 catalog_keys=["available_model_routes", "available_models", "available_service_tiers", "compaction_mode", "id", "messages", "provider_model", "provider_name", "provider_oauth_account_label", "session_id", "type"] info_ok=true`
    - `tui_parity::tests::config_toml_patch_preserves_comments_unknown_keys_and_bom` — `ok`
    - `tui_parity::tests::skills_discovery_and_creation_work_in_isolated_dirs` — `ok`
    - `tui_parity::tests::workspace_file_guard_blocks_traversal_and_protected_files` — `ok`
    - `tui_parity::tests::git_diff_stage_and_commit_work_in_temp_repo` — `ok`
    - `slash_commands::tests::parses_slash_inputs_and_ignores_double_slash` — `ok`
    - `slash_commands::tests::registry_covers_core_tui_command_categories` — `ok`
    - `slash_commands::tests::executes_desktop_and_skill_and_workflow_commands_without_daemon` — `ok`
  - **Real protocol bugs caught & fixed via live probe:**
    1. `alpha serve` rejects `Subscribe` without `working_dir` when creating a fresh session — `attach_session` now defaults `working_dir` to `current_dir()` / home directory when omitted.
    2. `alpha serve` emits `session`, `available_models_updated`, `input_shell_result`, and `todos` without an `id` field (`crates/alpha-protocol/src/wire/events.rs`) — `daemon_session.rs` now matches id-less typed reply frames FIFO against pending `ReplyExpectation::Typed(...)` requests.
- **Note on filtered test:** `opencode_acp::tests::live_opencode_acp_binary_round_trip_isolated_xdg` timed out after 45s in the initial unfiltered run (external live OpenCode binary/network timeout; unrelated to parity changes).
- **Frontend Typecheck & Production Build** (`desktop/`):
  - `npm run typecheck` (`tsc --noEmit`): `TYPECHECK_EXIT=0`.
  - `npm run build` (`tsc -b && vite build`): `BUILD_EXIT=0`, built in `11.40s` (`8199 modules transformed`).
- **Native Windows Release Build** (`cargo build --offline --release --manifest-path desktop/src-tauri/Cargo.toml --config "build.rustc-wrapper=''"`):
  - `RELEASE_EXIT=0`, finished in `3m 19s`, zero errors, zero warnings in new parity modules, zero Windows `ld.lld` symbol overflow.
  - Output binary: `D:\alpha-code-main\desktop\src-tauri\target\release\alpha-code-desktop.exe` (`32,268,288` bytes, `2026-12-21 15:49:59`).
  - Existing installed binary at `C:\Users\gokul\AppData\Local\ALPHA CODE\alpha-code-desktop.exe` was left untouched; copy or reinstall when ready.
