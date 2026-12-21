//! Unified TUI slash command registry, parser, and executor for Alpha Code Desktop.
//!
//! Mirrors `crates/alpha-tui/src/tui/app/commands_dispatch.rs` and `input_help.rs`.
//! Every slash command executes either against the shared `alpha serve` engine
//! (protocol requests / `runtime_command`), as an identical workflow prompt, as a
//! Desktop config/skill operation, or as a structured `ui_action` hint.

use crate::daemon_session::DaemonSessionManager;
use crate::tui_parity::{
    discover_skills, get_git_diff_snapshot, patch_alpha_config, read_alpha_config, ConfigPatchEntry,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SlashCommandDef {
    pub name: String,
    pub aliases: Vec<String>,
    pub category: String,
    pub args_hint: String,
    pub description: String,
    /// `daemon_request` | `runtime_command` | `agent_workflow` | `desktop_action` | `skill` | `platform_note`
    pub execution_kind: String,
    pub requires_daemon: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UiActionHint {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SlashCommandOutcome {
    pub handled: bool,
    pub ok: bool,
    pub command: String,
    pub kind: String,
    pub title: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_action: Option<UiActionHint>,
}

fn def(
    name: &str,
    aliases: &[&str],
    category: &str,
    args_hint: &str,
    description: &str,
    execution_kind: &str,
    requires_daemon: bool,
) -> SlashCommandDef {
    SlashCommandDef {
        name: name.to_string(),
        aliases: aliases.iter().map(|s| (*s).to_string()).collect(),
        category: category.to_string(),
        args_hint: args_hint.to_string(),
        description: description.to_string(),
        execution_kind: execution_kind.to_string(),
        requires_daemon,
    }
}

pub fn builtin_slash_commands() -> Vec<SlashCommandDef> {
    vec![
        // Conversation & Sessions
        def("/help", &["/commands"], "General", "[topic]", "Show slash commands or help for one command", "desktop_action", false),
        def("/clear", &[], "Session", "", "Clear conversation and start fresh in the active session", "daemon_request", true),
        def("/rewind", &[], "Session", "[N|undo]", "Rewind conversation to message N or undo the last rewind", "daemon_request", true),
        def("/compact", &[], "Session", "[mode reactive|proactive|semantic]", "Compact context now or switch compaction mode", "daemon_request", true),
        def("/cancel", &["/stop"], "Session", "", "Cancel the currently running generation", "daemon_request", true),
        def("/fork", &["/split"], "Session", "[prompt]", "Clone the active session into a new session", "daemon_request", true),
        def("/btw", &[], "Session", "<question>", "Fork a side question without interrupting the current session", "daemon_request", true),
        def("/transfer", &[], "Session", "", "Transfer a compacted handoff summary into a new session", "daemon_request", true),
        def("/rename", &[], "Session", "<title|--clear>", "Rename the active session or restore the generated title", "daemon_request", true),
        def("/save", &[], "Session", "[label]", "Bookmark the active session", "daemon_request", true),
        def("/unsave", &[], "Session", "", "Remove bookmark from the active session", "daemon_request", true),
        def("/resume", &["/sessions", "/active", "/catchup", "/back"], "Session", "", "Browse, search, and switch shared TUI & Desktop sessions", "desktop_action", false),
        def("/continue", &["/resumeall", "/resume-all"], "Session", "", "Resume interrupted live daemon sessions", "daemon_request", true),
        // Models & Routing
        def("/model", &[], "Models", "[name|name@provider]", "Open model picker or switch the active model", "daemon_request", true),
        def("/refresh-model-list", &[], "Models", "", "Force-refresh provider model catalogs from the daemon", "daemon_request", true),
        def("/effort", &[], "Models", "[none|minimal|low|medium|high|xhigh|max|persistent]", "Show or set reasoning effort", "daemon_request", true),
        def("/fast", &[], "Models", "[on|off|ultra|status|default on|default off]", "Control speed / service tier", "daemon_request", true),
        def("/transport", &[], "Models", "[auto|https|websocket]", "Show or set OpenAI connection transport", "runtime_command", true),
        def("/provider-test-coverage", &["/model-status"], "Models", "[provider] [model]", "Show live verification ledger for provider/model", "runtime_command", true),
        // Agents & Orchestration
        def("/agents", &[], "Agents", "[default|global] [role]", "Inspect or assign per-role agent models", "runtime_command", true),
        def("/subagent", &[], "Agents", "<prompt>", "Launch a subagent immediately in the active session", "daemon_request", true),
        def("/subagent-model", &[], "Agents", "[model|inherit]", "Show or override session subagent model", "daemon_request", true),
        def("/swarm", &[], "Agents", "[on|off|status]", "Enable, disable, or inspect multi-agent swarm mode", "daemon_request", true),
        def("/swarm-prompt", &[], "Agents", "", "Inspect or edit the active swarm routing prompt", "desktop_action", false),
        def("/autoreview", &[], "Agents", "[on|off|now|status]", "Control end-of-turn automatic reviewer", "daemon_request", true),
        def("/autojudge", &[], "Agents", "[on|off|now|status]", "Control end-of-turn completion judge", "daemon_request", true),
        def("/review", &[], "Agents", "[focus]", "Spawn a one-shot independent reviewer session", "runtime_command", true),
        def("/judge", &[], "Agents", "[focus]", "Spawn a one-shot completion judge session", "runtime_command", true),
        def("/poke", &[], "Agents", "[on|off|status]", "Toggle auto-poke for incomplete todos in config.toml", "desktop_action", false),
        // Engineering Workflows
        def("/plan", &[], "Workflows", "[goal]", "Draft a structured plan without editing files", "agent_workflow", false),
        def("/git", &[], "Workflows", "[status]", "Show git status and open the Diff inspector", "desktop_action", false),
        def("/diff", &[], "Workflows", "", "Open the workspace Git Diff viewer", "desktop_action", false),
        def("/commit", &[], "Workflows", "", "Ask the agent to create clean logical commits", "agent_workflow", false),
        def("/commit-push", &["/commit-and-push"], "Workflows", "", "Create logical commits and push to remote", "agent_workflow", false),
        def("/merge", &[], "Workflows", "", "Validate and merge current branch cleanly", "agent_workflow", false),
        def("/improve", &[], "Workflows", "[plan|resume|status|stop|focus]", "Run an autonomous repo-improvement loop", "agent_workflow", false),
        def("/refactor", &[], "Workflows", "[plan|resume|status|stop|focus]", "Run a ranked refactor loop with review", "agent_workflow", false),
        def("/test", &[], "Workflows", "[target]", "Run ALPHA CODE's verification orchestrator", "agent_workflow", false),
        def("/fix", &[], "Workflows", "", "Run recovery actions to repair stalled context", "agent_workflow", false),
        def("/triage", &[], "Workflows", "[focus]", "Triage open GitHub issues and fix safe bugs", "agent_workflow", false),
        def("/loop", &[], "Workflows", "<hours> [task]", "Continue working iteratively within a time budget", "agent_workflow", false),
        def("/overnight", &[], "Workflows", "[status|log|review|cancel]", "Manage overnight autonomous coordinator", "runtime_command", true),
        // Context, Memory & Skills
        def("/context", &[], "Context", "", "Inspect prompt/context composition and open Context tab", "runtime_command", true),
        def("/info", &[], "Context", "", "Show session metadata, provider, model, and usage", "runtime_command", true),
        def("/cache", &[], "Context", "[stats|extend|1h|5m]", "Show KV cache stats or switch Anthropic TTL", "runtime_command", true),
        def("/memory", &[], "Context", "[on|off|status|extract]", "Toggle memory or trigger extraction now", "daemon_request", true),
        def("/todos", &["/todo"], "Context", "[on|off|pin|panel|status]", "Open the live Todos & Plan inspector", "desktop_action", false),
        def("/skills", &[], "Context", "", "List discovered workspace and global skills", "desktop_action", false),
        def("/goals", &[], "Context", "", "Open session goals & plan panel", "desktop_action", false),
        def("/initiatives", &[], "Context", "", "Show active engineering initiatives", "runtime_command", true),
        def("/productivity", &["/stats", "/wrapped"], "Context", "", "Show session productivity summary", "runtime_command", true),
        // Auth, Usage & System
        def("/auth", &[], "System", "", "Show authentication status across providers", "runtime_command", true),
        def("/login", &[], "System", "[provider]", "Open Accounts or launch official provider CLI login", "desktop_action", false),
        def("/logout", &[], "System", "[provider]", "Log out of provider credentials", "runtime_command", true),
        def("/account", &["/accounts"], "System", "[provider]", "Open Accounts & multi-account switcher", "desktop_action", false),
        def("/usage", &[], "System", "[provider]", "Show live connected provider usage quotas", "runtime_command", true),
        def("/subscription", &["/hosted", "/subscribe"], "System", "", "Show hosted model billing & limit status", "runtime_command", true),
        def("/premium", &[], "System", "[0|1|2]", "Set Copilot premium request conservation mode", "runtime_command", true),
        def("/config", &[], "System", "[init|edit]", "Open Settings synced with ~/.alpha/config.toml", "desktop_action", false),
        def("/permissions", &["/permission"], "System", "", "Open Desktop & tool permissions", "desktop_action", false),
        def("/mcp", &[], "System", "", "Open MCP server integrations", "desktop_action", false),
        def("/tools", &[], "System", "", "Open live Tool Registry & toggles in Inspector", "desktop_action", false),
        def("/reload", &["/server-reload", "/restart"], "System", "", "Request graceful state-preserving daemon reload", "daemon_request", true),
        def("/telemetry", &[], "System", "[status]", "Show or update telemetry settings", "runtime_command", true),
        def("/remote", &["/ssh", "/cloud", "/local", "/mobile"], "System", "[args]", "Remote/cloud handoff status (via CLI when needed)", "runtime_command", true),
        def("/id", &[], "System", "", "Show active session/server ID", "desktop_action", false),
        def("/version", &[], "System", "", "Show ALPHA CODE version info", "desktop_action", false),
        def("/changelog", &[], "System", "", "Open activity & release notes", "desktop_action", false),
        def("/log", &[], "System", "mark [note]", "Write an ALPHA_LOG_MARK line to ~/.alpha/logs/", "desktop_action", false),
        // Voice, Vision & Display
        def("/jarvis", &[], "Voice & Vision", "[on|off|status]", "Open or toggle ALPHA VISION Jarvis assistant", "desktop_action", false),
        def("/voice", &[], "Voice & Vision", "", "Toggle Desktop voice input", "desktop_action", false),
        def("/dictate", &["/dictation"], "Voice & Vision", "", "Start dictation input", "desktop_action", false),
        def("/observe", &[], "Display", "", "Open Inspector live tool/context observation", "desktop_action", false),
        def("/splitview", &["/split-view"], "Display", "", "Open Inspector side-by-side context view", "desktop_action", false),
        def("/theme", &[], "Display", "[dark|light|system]", "Switch Desktop & config.toml theme", "desktop_action", false),
        def("/alignment", &[], "Display", "[centered|left]", "Save display alignment preference in config.toml", "desktop_action", false),
        def("/latex", &[], "Display", "[none|unicode|image]", "Save LaTeX rendering mode in config.toml", "desktop_action", false),
        def("/tool-call-details", &[], "Display", "[on|off]", "Toggle technical tool details in config.toml", "desktop_action", false),
        def("/reasoning", &["/thinking", "/thinking-display"], "Display", "[on|off|full|compact]", "Toggle reasoning display in config.toml", "desktop_action", false),
        def("/keys", &["/keybindings", "/hotkeys"], "Display", "", "Show Desktop & TUI keyboard shortcuts", "desktop_action", false),
        // Terminal-only compatibility notes
        def("/cls", &["/clear-view"], "Terminal-Only", "", "GUI equivalent: start a new session or collapse cards", "platform_note", false),
        def("/terminal-setup", &[], "Terminal-Only", "", "Terminal-only emulator setup; GUI shortcuts work natively", "platform_note", false),
        def("/screenshot-mode", &["/debug-visual", "/debug-fixture", "/update-sim", "/onboarding-preview", "/onboarding-sim"], "Terminal-Only", "", "Terminal render test utility; use WebView2 E2E in Desktop", "platform_note", false),
    ]
}

pub fn list_all_slash_commands(alpha_home: &Path, workspace_dir: Option<&Path>) -> Vec<SlashCommandDef> {
    let mut list = builtin_slash_commands();
    for skill in discover_skills(alpha_home, workspace_dir) {
        let name = format!("/{}", skill.name);
        if !list.iter().any(|c| c.name == name) {
            list.push(SlashCommandDef {
                name,
                aliases: Vec::new(),
                category: if skill.scope == "workspace" { "Workspace Skills" } else { "Global Skills" }.to_string(),
                args_hint: "[args]".to_string(),
                description: if skill.description.is_empty() {
                    format!("Run skill from {}", skill.source)
                } else {
                    skill.description
                },
                execution_kind: "skill".to_string(),
                requires_daemon: false,
            });
        }
    }
    list
}

/// Split raw command text into `(command, args_str, args_vec)`.
pub fn parse_slash_input(raw: &str) -> Option<(String, String, Vec<String>)> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") {
        return None;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let cmd = parts.next()?.to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim().to_string();
    let args: Vec<String> = if rest.is_empty() {
        Vec::new()
    } else {
        rest.split_whitespace().map(str::to_string).collect()
    };
    Some((cmd, rest, args))
}

fn outcome_ok(cmd: &str, kind: &str, title: &str, message: String, data: Option<Value>, ui_action: Option<UiActionHint>) -> SlashCommandOutcome {
    SlashCommandOutcome {
        handled: true,
        ok: true,
        command: cmd.to_string(),
        kind: kind.to_string(),
        title: title.to_string(),
        message,
        data,
        ui_action,
    }
}

fn outcome_err(cmd: &str, message: String) -> SlashCommandOutcome {
    SlashCommandOutcome {
        handled: true,
        ok: false,
        command: cmd.to_string(),
        kind: "error".to_string(),
        title: format!("{cmd} failed"),
        message,
        data: None,
        ui_action: None,
    }
}

fn workflow_prompt(cmd: &str, rest: &str) -> Option<String> {
    let focus = if rest.is_empty() { "the current task and workspace" } else { rest };
    match cmd {
        "/plan" => Some(format!(
            "Draft a structured implementation plan without editing any files for: {focus}\n\nInclude Goal, Scope, Approach, Validation, and Open Questions."
        )),
        "/commit" => Some(
            "Inspect the current uncommitted changes and create clean, logical git commits. Preserve unrelated work, validate as appropriate, and report created commits plus anything left uncommitted.".to_string()
        ),
        "/commit-push" | "/commit-and-push" => Some(
            "Inspect current uncommitted changes, group related changes into logical commits, preserve unrelated work, and run `git push` (never force-push). Report commits and push status.".to_string()
        ),
        "/merge" => Some(
            "Verify the worktree is clean and merge the current branch into main/master using a normal merge (never force-push or stash silently). Stop on conflicts and report validation status.".to_string()
        ),
        "/improve" => Some(format!(
            "Run ALPHA CODE's /improve workflow for: {focus}. Inspect the project, write a ranked todo list, apply high-leverage safe improvements, and validate."
        )),
        "/refactor" => Some(format!(
            "Run ALPHA CODE's /refactor workflow for: {focus}. Rank safe refactors, apply each batch cleanly, validate, and summarize remaining opportunities."
        )),
        "/test" => Some(format!(
            "Run ALPHA CODE's /test verification orchestrator for: {focus}. Run relevant checks, diagnose any failures, and report concrete verification evidence."
        )),
        "/fix" => Some(
            "Run recovery actions: inspect the last error or incomplete state, repair missing tool outputs or broken context, and summarize concrete next steps.".to_string()
        ),
        "/triage" => Some(format!(
            "Triage open issues for this repository with focus: {focus}. Classify each issue, fix clear-cut safe bugs, and summarize findings."
        )),
        "/loop" => Some(format!(
            "Continue working iteratively on the current objective with budget/instructions: {focus}."
        )),
        _ => None,
    }
}

fn require_attached<'a>(session_id: Option<&'a str>, cmd: &str) -> Result<&'a str, SlashCommandOutcome> {
    session_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            outcome_err(
                cmd,
                format!("{cmd} requires an active Shared Daemon session. Start or attach a daemon session first."),
            )
        })
}

fn extract_runtime_msg(val: &Value) -> (String, Value) {
    let msg = val
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("Command completed.")
        .to_string();
    let data = val.get("data").cloned().unwrap_or(Value::Null);
    (msg, data)
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_slash_command(
    daemon: &DaemonSessionManager,
    alpha_home: &Path,
    workspace_dir: Option<&Path>,
    session_id: Option<&str>,
    raw_input: &str,
) -> SlashCommandOutcome {
    let trimmed = raw_input.trim();

    // Direct shell shortcut: `!command`
    if let Some(shell_cmd) = trimmed.strip_prefix('!').map(str::trim) {
        if shell_cmd.is_empty() {
            return outcome_err("!", "Provide a shell command after `!`.".to_string());
        }
        if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
            match daemon.input_shell(sid, shell_cmd).await {
                Ok(val) => {
                    let res = val.get("result").cloned().unwrap_or(val);
                    let out = res.get("output").and_then(Value::as_str).unwrap_or("").to_string();
                    let code = res.get("exit_code").and_then(Value::as_i64);
                    return outcome_ok(
                        "!shell",
                        "shell_output",
                        &format!("$ {shell_cmd}{}", code.map(|c| format!(" (exit {c})")).unwrap_or_default()),
                        out,
                        Some(res),
                        None,
                    );
                }
                Err(e) => return outcome_err("!shell", e.message),
            }
        }
        return outcome_err("!shell", "Attach a Shared Daemon session (or run inside Workspace Terminal) to execute `!` commands.".to_string());
    }

    let Some((cmd, rest, args)) = parse_slash_input(trimmed) else {
        return SlashCommandOutcome {
            handled: false,
            ok: true,
            command: String::new(),
            kind: "passthrough".to_string(),
            title: String::new(),
            message: String::new(),
            data: None,
            ui_action: None,
        };
    };

    // Check workflow prompts first.
    if let Some(prompt) = workflow_prompt(&cmd, &rest) {
        return outcome_ok(
            &cmd,
            "agent_prompt",
            &format!("Running {cmd}"),
            prompt.clone(),
            None,
            Some(UiActionHint {
                action: "send_agent_prompt".to_string(),
                target: None,
                payload: Some(json!({ "prompt": prompt })),
            }),
        );
    }

    // Check exact slash commands.
    match cmd.as_str() {
        "/help" | "/commands" => {
            let cmds = list_all_slash_commands(alpha_home, workspace_dir);
            let msg = if let Some(topic) = args.first() {
                let norm = format!("/{}", topic.trim_start_matches('/').to_ascii_lowercase());
                if let Some(found) = cmds.iter().find(|c| c.name == norm || c.aliases.contains(&norm)) {
                    format!("{} {} — {}\nCategory: {} · Kind: {}", found.name, found.args_hint, found.description, found.category, found.execution_kind)
                } else {
                    format!("No help entry found for `{topic}`.")
                }
            } else {
                format!("{} slash commands and skills available. Press Ctrl+K to search or type `/` in the composer.", cmds.len())
            };
            outcome_ok(&cmd, "info", "Slash Commands", msg, Some(serde_json::to_value(cmds).unwrap_or(json!([]))), None)
        }
        "/clear" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.ack_action(sid, json!({ "type": "clear" })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Session cleared", "Conversation history cleared in the shared daemon.".into(), None, Some(UiActionHint { action: "refresh_history".into(), target: Some(sid.into()), payload: None })),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/cancel" | "/stop" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.cancel(sid).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Generation cancelled", "Sent cancel signal to the active daemon session.".into(), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/rewind" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            if args.first().map(|s| s.eq_ignore_ascii_case("undo")).unwrap_or(false) {
                return match daemon.ack_action(sid, json!({ "type": "rewind_undo" })).await {
                    Ok(_) => outcome_ok(&cmd, "daemon_reply", "Rewind undone", "Restored the previously rewound messages.".into(), None, Some(UiActionHint { action: "refresh_history".into(), target: Some(sid.into()), payload: None })),
                    Err(e) => outcome_err(&cmd, e.message),
                };
            }
            if let Some(n_str) = args.first() {
                let Ok(n) = n_str.parse::<usize>() else {
                    return outcome_err(&cmd, "Usage: /rewind <message-number> or /rewind undo".into());
                };
                return match daemon.ack_action(sid, json!({ "type": "rewind", "message_index": n })).await {
                    Ok(_) => outcome_ok(&cmd, "daemon_reply", "Conversation rewound", format!("Rewound session to message #{n}. Use /rewind undo to restore."), None, Some(UiActionHint { action: "refresh_history".into(), target: Some(sid.into()), payload: None })),
                    Err(e) => outcome_err(&cmd, e.message),
                };
            }
            outcome_ok(&cmd, "info", "Rewind", "Use `/rewind <N>` to rewind to message N (1-based) or click Edit/Rewind on any message. `/rewind undo` restores it.".into(), None, None)
        }
        "/compact" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            if args.first().map(|s| s.eq_ignore_ascii_case("mode")).unwrap_or(false) {
                if let Some(mode) = args.get(1) {
                    let m = mode.to_ascii_lowercase();
                    if !matches!(m.as_str(), "reactive" | "proactive" | "semantic") {
                        return outcome_err(&cmd, "Mode must be reactive, proactive, or semantic.".into());
                    }
                    let _ = patch_alpha_config(alpha_home, &[ConfigPatchEntry { section: "compaction".into(), key: "mode".into(), value: format!("\"{m}\"") }]);
                    return match daemon.ack_action(sid, json!({ "type": "set_compaction_mode", "mode": m })).await {
                        Ok(_) => outcome_ok(&cmd, "daemon_reply", "Compaction mode updated", format!("Set compaction mode to `{m}`."), None, None),
                        Err(e) => outcome_err(&cmd, e.message),
                    };
                }
                let cfg = read_alpha_config(alpha_home);
                return outcome_ok(&cmd, "info", "Compaction mode", format!("Current mode: `{}`", cfg.compaction_mode), None, None);
            }
            match daemon.simple_action(sid, json!({ "type": "compact" })).await {
                Ok(v) => outcome_ok(&cmd, "daemon_reply", "Context compacted", v.get("message").and_then(Value::as_str).unwrap_or("Compaction requested.").to_string(), Some(v), None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/fork" | "/split" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.simple_action(sid, json!({ "type": "split" })).await {
                Ok(v) => {
                    let new_sid = v.get("new_session_id").or_else(|| v.get("session_id")).and_then(Value::as_str).map(str::to_string);
                    outcome_ok(&cmd, "daemon_reply", "Session forked", format!("Created forked session {}", new_sid.as_deref().unwrap_or("(new)")), Some(v), new_sid.map(|target| UiActionHint {
                        action: "switch_session".into(),
                        target: Some(target),
                        payload: (!rest.is_empty()).then(|| json!({ "initial_prompt": rest })),
                    }))
                }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/btw" => {
            if rest.is_empty() {
                return outcome_err(&cmd, "Usage: /btw <side question>".into());
            }
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.simple_action(sid, json!({ "type": "split" })).await {
                Ok(v) => {
                    let new_sid = v.get("new_session_id").or_else(|| v.get("session_id")).and_then(Value::as_str).map(str::to_string);
                    outcome_ok(&cmd, "daemon_reply", "Side question forked", format!("Forked to ask: {rest}"), Some(v), new_sid.map(|target| UiActionHint {
                        action: "switch_session".into(),
                        target: Some(target),
                        payload: Some(json!({ "initial_prompt": rest })),
                    }))
                }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/transfer" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.simple_action(sid, json!({ "type": "transfer" })).await {
                Ok(v) => {
                    let new_sid = v.get("new_session_id").or_else(|| v.get("session_id")).and_then(Value::as_str).map(str::to_string);
                    outcome_ok(&cmd, "daemon_reply", "Session transferred", "Created compacted handoff session.".into(), Some(v), new_sid.map(|target| UiActionHint { action: "switch_session".into(), target: Some(target), payload: None }))
                }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/rename" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            let title = if rest.is_empty() || rest == "--clear" { None } else { Some(rest.clone()) };
            match daemon.ack_action(sid, json!({ "type": "rename_session", "title": title })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Session renamed", title.map(|t| format!("Renamed to \"{t}\".")).unwrap_or_else(|| "Cleared custom title.".into()), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/save" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            let label = (!rest.is_empty()).then_some(rest);
            match daemon.ack_action(sid, json!({ "type": "set_session_saved", "saved": true, "label": label })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Session bookmarked", "Saved to the Saved filter.".into(), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/unsave" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.ack_action(sid, json!({ "type": "set_session_saved", "saved": false })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Bookmark removed", "Removed bookmark from session.".into(), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/continue" | "/resumeall" | "/resume-all" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.simple_action(sid, json!({ "type": "resume_all_sessions" })).await {
                Ok(v) => outcome_ok(&cmd, "daemon_reply", "Resume all", v.get("message").and_then(Value::as_str).unwrap_or("Requested continuation of interrupted sessions.").to_string(), Some(v), None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/model" => {
            if rest.is_empty() {
                return outcome_ok(&cmd, "ui_action", "Model selector", "Opening model selector.".into(), None, Some(UiActionHint { action: "open_model_picker".into(), target: None, payload: None }));
            }
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.ack_action(sid, json!({ "type": "set_model", "model": rest })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Model switched", format!("Switched active model to `{rest}`."), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/refresh-model-list" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.ack_action(sid, json!({ "type": "refresh_models" })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Refreshing models", "Requested provider model catalog refresh.".into(), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/effort" => {
            if rest.is_empty() {
                return outcome_ok(&cmd, "ui_action", "Reasoning effort", "Opening model & effort controls.".into(), None, Some(UiActionHint { action: "open_model_picker".into(), target: None, payload: None }));
            }
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.ack_action(sid, json!({ "type": "set_reasoning_effort", "effort": rest.to_ascii_lowercase() })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Effort updated", format!("Set reasoning effort to `{rest}`."), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/fast" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            let arg = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "status".into());
            let tier = match arg.as_str() {
                "on" | "priority" | "fast" => Some("priority"),
                "ultra" | "ultrafast" => Some("ultrafast"),
                "off" | "standard" => Some("off"),
                _ => None,
            };
            if let Some(t) = tier {
                match daemon.ack_action(sid, json!({ "type": "set_service_tier", "service_tier": t })).await {
                    Ok(_) => outcome_ok(&cmd, "daemon_reply", "Speed mode updated", format!("Set service tier to `{t}`."), None, None),
                    Err(e) => outcome_err(&cmd, e.message),
                }
            } else {
                match daemon.runtime_command(sid, "fast", args).await {
                    Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", "Fast mode", m, Some(d), None) }
                    Err(e) => outcome_err(&cmd, e.message),
                }
            }
        }
        "/subagent-model" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            let model = if rest.is_empty() || rest.eq_ignore_ascii_case("inherit") { None } else { Some(rest.clone()) };
            if args.is_empty() {
                return match daemon.runtime_command(sid, "subagent_model", Vec::new()).await {
                    Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", "Subagent model", m, Some(d), None) }
                    Err(e) => outcome_err(&cmd, e.message),
                };
            }
            match daemon.ack_action(sid, json!({ "type": "set_subagent_model", "model": model })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Subagent model updated", format!("Subagent model set to `{}`.", model.as_deref().unwrap_or("inherit")), None, None),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/subagent" => {
            if rest.is_empty() {
                return outcome_err(&cmd, "Usage: /subagent <prompt>".into());
            }
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.ack_action(sid, json!({ "type": "run_subagent", "prompt": rest, "subagent_type": "general" })).await {
                Ok(_) => outcome_ok(&cmd, "daemon_reply", "Subagent launched", "Started subagent in the active daemon session.".into(), None, Some(UiActionHint { action: "open_inspector".into(), target: Some("swarm".into()), payload: None })),
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/swarm" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            if let Some(a) = args.first().map(|s| s.to_ascii_lowercase()) {
                if a == "on" || a == "off" {
                    let enabled = a == "on";
                    return match daemon.ack_action(sid, json!({ "type": "set_feature", "feature": "Swarm", "enabled": enabled })).await {
                        Ok(_) => outcome_ok(&cmd, "daemon_reply", "Swarm updated", format!("Swarm {} for this session.", if enabled { "enabled" } else { "disabled" }), None, Some(UiActionHint { action: "open_inspector".into(), target: Some("swarm".into()), payload: None })),
                        Err(e) => outcome_err(&cmd, e.message),
                    };
                }
            }
            match daemon.runtime_command(sid, "swarm", args).await {
                Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", "Swarm status", m, Some(d), Some(UiActionHint { action: "open_inspector".into(), target: Some("swarm".into()), payload: None })) }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/memory" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            if let Some(a) = args.first().map(|s| s.to_ascii_lowercase()) {
                if a == "on" || a == "off" {
                    let enabled = a == "on";
                    return match daemon.ack_action(sid, json!({ "type": "set_feature", "feature": "Memory", "enabled": enabled })).await {
                        Ok(_) => outcome_ok(&cmd, "daemon_reply", "Memory updated", format!("Memory {} for this session.", if enabled { "enabled" } else { "disabled" }), None, None),
                        Err(e) => outcome_err(&cmd, e.message),
                    };
                }
                if a == "extract" {
                    return match daemon.ack_action(sid, json!({ "type": "trigger_memory_extraction" })).await {
                        Ok(_) => outcome_ok(&cmd, "daemon_reply", "Memory extraction", "Triggered immediate memory extraction.".into(), None, None),
                        Err(e) => outcome_err(&cmd, e.message),
                    };
                }
            }
            match daemon.runtime_command(sid, "memory", args).await {
                Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", "Memory", m, Some(d), None) }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/autoreview" | "/autojudge" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            let rt_name = cmd.trim_start_matches('/');
            let feat = if rt_name == "autoreview" { "Autoreview" } else { "Autojudge" };
            if let Some(a) = args.first().map(|s| s.to_ascii_lowercase()) {
                if a == "on" || a == "off" {
                    let enabled = a == "on";
                    return match daemon.ack_action(sid, json!({ "type": "set_feature", "feature": feat, "enabled": enabled })).await {
                        Ok(_) => outcome_ok(&cmd, "daemon_reply", feat, format!("{feat} {}.", if enabled { "enabled" } else { "disabled" }), None, None),
                        Err(e) => outcome_err(&cmd, e.message),
                    };
                }
            }
            match daemon.runtime_command(sid, rt_name, args).await {
                Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", feat, m, Some(d), None) }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        "/reload" | "/server-reload" | "/restart" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            match daemon.runtime_command(sid, "server_reload", Vec::new()).await {
                Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", "Daemon reload", m, Some(d), None) }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        // Pass-through `runtime_command` handlers
        "/agents" | "/context" | "/info" | "/cache" | "/transport" | "/telemetry"
        | "/subscription" | "/hosted" | "/subscribe" | "/overnight" | "/productivity"
        | "/stats" | "/wrapped" | "/initiatives" | "/premium" | "/provider-test-coverage"
        | "/model-status" | "/review" | "/judge" | "/auth" | "/logout" | "/usage"
        | "/remote" | "/ssh" | "/cloud" | "/local" | "/mobile" => {
            let sid = match require_attached(session_id, &cmd) { Ok(s) => s, Err(o) => return o };
            let rt_cmd = match cmd.as_str() {
                "/hosted" | "/subscribe" => "subscription",
                "/stats" | "/wrapped" => "productivity",
                "/model-status" => "provider_test_coverage",
                "/provider-test-coverage" => "provider_test_coverage",
                "/ssh" | "/cloud" | "/local" | "/mobile" => "remote",
                other => other.trim_start_matches('/'),
            };
            let ui_action = match rt_cmd {
                "context" | "cache" => Some(UiActionHint { action: "open_inspector".into(), target: Some("context".into()), payload: None }),
                "agents" | "review" | "judge" => Some(UiActionHint { action: "open_inspector".into(), target: Some("swarm".into()), payload: None }),
                _ => None,
            };
            match daemon.runtime_command(sid, rt_cmd, args).await {
                Ok(v) => { let (m, d) = extract_runtime_msg(&v); outcome_ok(&cmd, "runtime_command", &cmd, m, Some(d), ui_action) }
                Err(e) => outcome_err(&cmd, e.message),
            }
        }
        // Desktop-native & config.toml commands
        "/poke" => {
            let cfg = read_alpha_config(alpha_home);
            let next = match args.first().map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("on") => Some(true),
                Some("off") => Some(false),
                Some("status") => None,
                _ => Some(!cfg.auto_poke),
            };
            if let Some(enabled) = next {
                match patch_alpha_config(alpha_home, &[ConfigPatchEntry { section: "features".into(), key: "auto_poke".into(), value: enabled.to_string() }]) {
                    Ok(_) => outcome_ok(&cmd, "info", "Auto-poke", format!("Auto-poke {} in config.toml.", if enabled { "enabled" } else { "disabled" }), None, None),
                    Err(e) => outcome_err(&cmd, e),
                }
            } else {
                outcome_ok(&cmd, "info", "Auto-poke", format!("Auto-poke is {}.", if cfg.auto_poke { "enabled" } else { "disabled" }), None, None)
            }
        }
        "/theme" => {
            if let Some(mode) = args.first().map(|s| s.to_ascii_lowercase()) {
                if matches!(mode.as_str(), "dark" | "light" | "system") {
                    let _ = patch_alpha_config(alpha_home, &[ConfigPatchEntry { section: "display".into(), key: "theme".into(), value: format!("\"{mode}\"") }]);
                    return outcome_ok(&cmd, "ui_action", "Theme updated", format!("Switched theme to `{mode}`."), None, Some(UiActionHint { action: "set_theme".into(), target: Some(mode), payload: None }));
                }
            }
            outcome_ok(&cmd, "ui_action", "Appearance", "Opening Appearance settings.".into(), None, Some(UiActionHint { action: "open_settings".into(), target: Some("appearance".into()), payload: None }))
        }
        "/alignment" | "/latex" | "/tool-call-details" | "/reasoning" | "/thinking" | "/thinking-display" => {
            let (sec, key, val) = match cmd.as_str() {
                "/alignment" if matches!(args.first().map(String::as_str), Some("centered" | "left")) => {
                    ("display", "centered", (args[0] == "centered").to_string())
                }
                "/latex" if matches!(args.first().map(String::as_str), Some("none" | "unicode" | "image")) => {
                    ("display", "latex_rendering", format!("\"{}\"", args[0]))
                }
                "/tool-call-details" if matches!(args.first().map(String::as_str), Some("on" | "off")) => {
                    ("display", "tool_call_details", (args[0] == "on").to_string())
                }
                "/reasoning" | "/thinking" | "/thinking-display" if matches!(args.first().map(String::as_str), Some("on" | "off")) => {
                    ("display", "show_thinking", (args[0] == "on").to_string())
                }
                _ => {
                    return outcome_ok(&cmd, "ui_action", "Display settings", "Opening Appearance & Display settings.".into(), None, Some(UiActionHint { action: "open_settings".into(), target: Some("appearance".into()), payload: None }));
                }
            };
            match patch_alpha_config(alpha_home, &[ConfigPatchEntry { section: sec.into(), key: key.into(), value: val.clone() }]) {
                Ok(_) => outcome_ok(&cmd, "info", "Preference saved", format!("Updated [{sec}].{key} = {val} in config.toml."), None, None),
                Err(e) => outcome_err(&cmd, e),
            }
        }
        "/git" | "/diff" => {
            let msg = if let Some(ws) = workspace_dir {
                match get_git_diff_snapshot(ws, None, false) {
                    Ok(snap) => format!("Branch: {} · {} changed file(s)", snap.branch, snap.files.len()),
                    Err(e) => e,
                }
            } else {
                "Select a workspace to inspect git status and diffs.".into()
            };
            outcome_ok(&cmd, "ui_action", "Git & Diff", msg, None, Some(UiActionHint { action: "open_inspector".into(), target: Some("diff".into()), payload: None }))
        }
        "/todos" | "/todo" | "/goals" => {
            outcome_ok(&cmd, "ui_action", "Todos & Plan", "Opening Todos & Plan inspector.".into(), None, Some(UiActionHint { action: "open_inspector".into(), target: Some("todos".into()), payload: None }))
        }
        "/tools" => {
            outcome_ok(&cmd, "ui_action", "Tool Registry", "Opening Tools & MCP inspector.".into(), None, Some(UiActionHint { action: "open_inspector".into(), target: Some("tools".into()), payload: None }))
        }
        "/observe" | "/splitview" | "/split-view" => {
            outcome_ok(&cmd, "ui_action", "Inspector", "Opening live context inspector.".into(), None, Some(UiActionHint { action: "open_inspector".into(), target: Some("side_panel".into()), payload: None }))
        }
        "/skills" => {
            let skills = discover_skills(alpha_home, workspace_dir);
            let lines = if skills.is_empty() {
                "No skills found yet. Add SKILL.md under `.alpha/skills/<name>/` or `~/.alpha/skills/<name>/`.".to_string()
            } else {
                skills.iter().map(|s| format!("/{} ({}) — {}", s.name, s.scope, s.description)).collect::<Vec<_>>().join("\n")
            };
            outcome_ok(&cmd, "info", &format!("Skills ({})", skills.len()), lines, Some(serde_json::to_value(skills).unwrap_or(json!([]))), Some(UiActionHint { action: "open_settings".into(), target: Some("accounts".into()), payload: None }))
        }
        "/resume" | "/sessions" | "/active" | "/catchup" | "/back" => {
            outcome_ok(&cmd, "ui_action", "Sessions", "Focusing shared sessions sidebar.".into(), None, Some(UiActionHint { action: "open_sessions".into(), target: None, payload: None }))
        }
        "/config" => {
            outcome_ok(&cmd, "ui_action", "Settings", "Opening Settings (synced with ~/.alpha/config.toml).".into(), None, Some(UiActionHint { action: "open_settings".into(), target: Some("general".into()), payload: None }))
        }
        "/permissions" | "/permission" => {
            outcome_ok(&cmd, "ui_action", "Permissions", "Opening Permissions settings.".into(), None, Some(UiActionHint { action: "open_settings".into(), target: Some("permissions".into()), payload: None }))
        }
        "/mcp" => {
            outcome_ok(&cmd, "ui_action", "MCP", "Opening MCP integrations.".into(), None, Some(UiActionHint { action: "open_settings".into(), target: Some("mcp".into()), payload: None }))
        }
        "/login" | "/account" | "/accounts" => {
            let provider = args.first().cloned();
            outcome_ok(&cmd, "ui_action", "Accounts", "Opening Accounts & provider authentication.".into(), None, Some(UiActionHint { action: "open_settings".into(), target: Some("accounts".into()), payload: provider.map(|p| json!({ "provider": p })) }))
        }
        "/jarvis" => {
            outcome_ok(&cmd, "ui_action", "ALPHA VISION", "Opening ALPHA VISION Jarvis assistant.".into(), None, Some(UiActionHint { action: "open_vision".into(), target: None, payload: None }))
        }
        "/voice" | "/dictate" | "/dictation" => {
            outcome_ok(&cmd, "ui_action", "Voice input", "Toggling voice capture.".into(), None, Some(UiActionHint { action: "toggle_voice".into(), target: None, payload: None }))
        }
        "/swarm-prompt" => {
            outcome_ok(&cmd, "info", "Swarm prompt", "Override swarm routing by creating `.alpha/swarm-prompt.md` in your workspace or `~/.alpha/swarm-prompt.md` globally. Restart or `/reload` after editing.".into(), None, None)
        }
        "/keys" | "/keybindings" | "/hotkeys" => {
            outcome_ok(&cmd, "info", "Keyboard shortcuts", "Ctrl+K: Command palette · Ctrl+Shift+Space: ALPHA VISION · Alt+B: Background running tool · Enter: Send (queues when streaming) · Esc: Close overlay / cancel".into(), None, None)
        }
        "/id" => {
            outcome_ok(&cmd, "info", "Session ID", format!("Session: {}", session_id.unwrap_or("(no active daemon session)")), None, None)
        }
        "/version" => {
            outcome_ok(&cmd, "info", "ALPHA CODE", format!("ALPHA CODE Desktop v{} (Shared Daemon NDJSON Parity)", env!("CARGO_PKG_VERSION")), None, None)
        }
        "/changelog" => {
            outcome_ok(&cmd, "ui_action", "Activity", "Opening Activity & diagnostics.".into(), None, Some(UiActionHint { action: "open_route".into(), target: Some("activity".into()), payload: None }))
        }
        "/log" => {
            let note = if args.first().map(|s| s == "mark").unwrap_or(false) {
                args[1..].join(" ")
            } else {
                rest
            };
            crate::logger::log_event("INFO", &format!("ALPHA_LOG_MARK session={} note={}", session_id.unwrap_or("none"), note));
            outcome_ok(&cmd, "info", "Log mark recorded", format!("Wrote ALPHA_LOG_MARK to Desktop log: {note}"), None, None)
        }
        "/cls" | "/clear-view" => {
            outcome_ok(&cmd, "info", "Terminal-only command", "`/cls` clears ANSI terminal scrollback. In Desktop, start a New Session or collapse cards.".into(), None, None)
        }
        "/terminal-setup" => {
            outcome_ok(&cmd, "info", "Terminal-only command", "`/terminal-setup` configures terminal emulator keybindings. Desktop shortcuts work natively.".into(), None, None)
        }
        "/screenshot-mode" | "/debug-visual" | "/debug-fixture" | "/update-sim" | "/onboarding-preview" | "/onboarding-sim" => {
            outcome_ok(&cmd, "info", "Terminal-only command", format!("`{cmd}` is a ratatui terminal debug utility. Desktop uses WebView2 E2E visual checks."), None, None)
        }
        _ => {
            // Match discovered skill `/<skill-name> [args]`.
            let skill_name = cmd.trim_start_matches('/');
            let skills = discover_skills(alpha_home, workspace_dir);
            if let Some(skill) = skills.into_iter().find(|s| s.name.eq_ignore_ascii_case(skill_name)) {
                let prompt = if rest.is_empty() {
                    format!("Apply skill `{}`.", skill.name)
                } else {
                    rest
                };
                return outcome_ok(
                    &cmd,
                    "agent_prompt",
                    &format!("Skill: /{}", skill.name),
                    prompt.clone(),
                    Some(serde_json::to_value(skill.clone()).unwrap_or(Value::Null)),
                    Some(UiActionHint {
                        action: "send_agent_prompt".into(),
                        target: None,
                        payload: Some(json!({ "prompt": prompt, "active_skill": skill.name })),
                    }),
                );
            }
            outcome_err(&cmd, format!("Unknown command `{cmd}`. Type `/help` or press Ctrl+K to browse all commands and skills."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_slash_inputs_and_ignores_double_slash() {
        assert_eq!(parse_slash_input("hello"), None);
        assert_eq!(parse_slash_input("// comment"), None);
        let (c, r, a) = parse_slash_input("/model gemini-pro-orchestrator-neon").unwrap();
        assert_eq!(c, "/model");
        assert_eq!(r, "gemini-pro-orchestrator-neon");
        assert_eq!(a, vec!["gemini-pro-orchestrator-neon"]);
    }

    #[test]
    fn registry_covers_core_tui_command_categories() {
        let cmds = builtin_slash_commands();
        for required in [
            "/help", "/clear", "/rewind", "/compact", "/cancel", "/fork", "/btw",
            "/transfer", "/rename", "/save", "/unsave", "/resume", "/model", "/effort",
            "/fast", "/agents", "/subagent", "/swarm", "/autoreview", "/autojudge",
            "/review", "/judge", "/poke", "/plan", "/git", "/diff", "/commit",
            "/improve", "/refactor", "/test", "/fix", "/context", "/info", "/cache",
            "/memory", "/todos", "/skills", "/auth", "/login", "/usage", "/config",
            "/mcp", "/tools", "/reload", "/jarvis", "/voice", "/theme", "/cls",
        ] {
            assert!(
                cmds.iter().any(|c| c.name == required),
                "missing slash command {required}"
            );
        }
    }

    #[tokio::test]
    async fn executes_desktop_and_skill_and_workflow_commands_without_daemon() {
        let dir = std::env::temp_dir().join(format!("alpha-slash-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::tui_parity::save_custom_skill(
            &dir,
            None,
            "global",
            "ship-check",
            "---\nname: ship-check\ndescription: Pre-ship checklist\n---\nVerify builds.\n",
        )
        .unwrap();

        let daemon = DaemonSessionManager::default();
        let help = execute_slash_command(&daemon, &dir, None, None, "/help").await;
        assert!(help.ok && help.handled);

        let poke = execute_slash_command(&daemon, &dir, None, None, "/poke off").await;
        assert!(poke.ok);
        assert!(!read_alpha_config(&dir).auto_poke);

        let plan = execute_slash_command(&daemon, &dir, None, None, "/plan add dark toggle").await;
        assert!(plan.ok && plan.kind == "agent_prompt");
        assert_eq!(plan.ui_action.unwrap().action, "send_agent_prompt");

        let skill = execute_slash_command(&daemon, &dir, None, None, "/ship-check now").await;
        assert!(skill.ok && skill.kind == "agent_prompt");
        assert_eq!(
            skill.ui_action.unwrap().payload.unwrap()["active_skill"],
            "ship-check"
        );

        let need_daemon = execute_slash_command(&daemon, &dir, None, None, "/rewind 2").await;
        assert!(!need_daemon.ok);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
