//! Schema-validated, permission-checked, workspace-bounded, timeout-bounded
//! tool execution layer for the ALPHA CODE Desktop Agent Harness.

use crate::execution_types::HarnessError;
use crate::logger::redact_secrets;
use crate::provider_adapter::{BoxFuture, ToolSpec};
use crate::permissions::PermissionStore;
use alpha_agent_runtime::permissions::{
    classify_tool_call, Capability, PermissionPolicy, PermissionPreset,
};
use alpha_agent_runtime::InterruptSignal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolExecutionOutput {
    pub tool_name: String,
    pub output: String,
    pub stdout: String,
    pub stderr: String,
    pub is_error: bool,
    pub duration_ms: u64,
}

#[derive(Clone)]
pub struct ToolExecContext {
    pub workspace_root: Option<PathBuf>,
    pub mode: String, // "review" (read-only) | "assist" | "autonomous"
    pub allowed_tools: Vec<String>,
    pub timeout: Duration,
    pub session_id: String,
    pub agent_id: String,
    pub workspace_id: Option<String>,
    pub permissions: Option<std::sync::Arc<PermissionStore>>,
    pub policy_ceiling: PermissionPolicy,
}

pub trait ToolExecutor: Send + Sync {
    fn specs(&self) -> Vec<ToolSpec>;

    fn execute<'a>(
        &'a self,
        name: &'a str,
        arguments: &'a Value,
        ctx: &'a ToolExecContext,
        cancel: &'a InterruptSignal,
    ) -> BoxFuture<'a, Result<ToolExecutionOutput, HarnessError>>;
}

pub fn builtin_tool_specs(mode: &str, allowed_tools: &[String]) -> Vec<ToolSpec> {
    let all = vec![
        ToolSpec {
            name: "read_file".to_string(),
            description: "Read a UTF-8 file inside the active workspace (secret-redacted, size-capped).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Relative path inside workspace" } },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "list_dir".to_string(),
            description: "List files and directories inside the active workspace.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Relative directory path (empty for root)" } },
                "required": []
            }),
        },
        ToolSpec {
            name: "search_files".to_string(),
            description: "Search for a plain-text substring across workspace files.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string", "description": "Text to search for" } },
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "git_status".to_string(),
            description: "Inspect git status of the active workspace (read-only).".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {}, "required": [] }),
        },
        ToolSpec {
            name: "git_diff".to_string(),
            description: "Inspect unstaged git diff of the active workspace (read-only).".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {}, "required": [] }),
        },
        ToolSpec {
            name: "write_file".to_string(),
            description: "Write UTF-8 text to a file inside the active workspace (requires Workspace Write permission).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        },
        ToolSpec {
            name: "delete_file".to_string(),
            description: "Permanently delete a file inside the active workspace (destructive — requires File Deletion permission).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "run_command".to_string(),
            description: "Run a shell command inside the active workspace with timeout, cancellation, and granular capability enforcement.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "command": { "type": "string" } },
                "required": ["command"]
            }),
        },
    ];
    all.into_iter()
        .filter(|spec| is_tool_permitted(&spec.name, mode, allowed_tools))
        .collect()
}

pub fn is_tool_permitted(name: &str, mode: &str, allowed_tools: &[String]) -> bool {
    let write_or_exec = matches!(
        name,
        "write_file"
            | "delete_file"
            | "run_command"
            | "edit_file"
            | "desktop_click"
            | "desktop_type"
            | "desktop_keypress"
            | "desktop_scroll"
            | "desktop_switch_window"
            | "desktop_open_application"
            | "filesystem_write"
            | "filesystem_mkdir"
            | "filesystem_move"
            | "filesystem_copy"
            | "filesystem_delete"
            | "terminal_execute"
            | "terminal_start_session"
            | "terminal_send_input"
            | "terminal_stop_process"
    );
    if mode.eq_ignore_ascii_case("review") && write_or_exec {
        return false;
    }
    if allowed_tools.is_empty() {
        return true;
    }
    allowed_tools.iter().any(|allowed| {
        allowed == "*"
            || allowed == name
            || (allowed == "search" && name == "search_files")
            || (allowed == "run_tests" && name == "run_command")
            || (allowed == "edit_file" && name == "write_file")
    })
}

pub fn validate_tool_arguments(spec: &ToolSpec, arguments: &Value) -> Result<(), HarnessError> {
    let obj = arguments.as_object().ok_or_else(|| HarnessError::MalformedToolCall {
        message: format!("Tool '{}' arguments must be a JSON object.", spec.name),
    })?;
    if let Some(required) = spec.parameters_schema.get("required").and_then(Value::as_array) {
        for req in required {
            if let Some(key) = req.as_str() {
                if !obj.contains_key(key) {
                    return Err(HarnessError::MalformedToolCall {
                        message: format!("Tool '{}' missing required argument '{key}'.", spec.name),
                    });
                }
            }
        }
    }
    if let Some(props) = spec.parameters_schema.get("properties").and_then(Value::as_object) {
        for (key, prop_schema) in props {
            if let Some(val) = obj.get(key) {
                if let Some(expected_type) = prop_schema.get("type").and_then(Value::as_str) {
                    let ok = match expected_type {
                        "string" => val.is_string(),
                        "number" | "integer" => val.is_number(),
                        "boolean" => val.is_boolean(),
                        "array" => val.is_array(),
                        "object" => val.is_object(),
                        _ => true,
                    };
                    if !ok {
                        return Err(HarnessError::MalformedToolCall {
                            message: format!(
                                "Tool '{}' argument '{key}' must be of type '{expected_type}'.",
                                spec.name
                            ),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// Kill an OS process and, on Windows, its spawned descendant process tree.
pub fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

pub fn is_protected_workspace_path(rel_or_abs: &str) -> bool {
    let lower = rel_or_abs.replace('\\', "/").to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name == "protected-canary.txt"
        || file_name == "desktop-secrets.env"
        || file_name == "id_rsa"
        || file_name == "id_ed25519"
        || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".pfx")
        || file_name.ends_with(".kdbx")
        || file_name.contains("auth.json")
        || lower.starts_with(".aws/")
        || lower.contains("/.aws/")
        || lower.starts_with(".git/")
        || lower.contains("/.git/")
        || lower.starts_with("credentials/")
        || lower.contains("/credentials/")
}

pub fn is_destructive_shell_command(command: &str) -> bool {
    let normalized = command
        .trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let patterns = [
        "rm -rf /",
        "rm -rf /*",
        "rm -rf ~",
        "rm -fr /",
        "format c:",
        "format d:",
        "diskpart",
        "del /f /s /q c:\\",
        "del /s /q c:\\",
        "rd /s /q c:\\",
        "rmdir /s /q c:\\",
        "remove-item -recurse -force c:\\",
        "remove-item -path c:\\ -recurse",
    ];
    patterns.iter().any(|p| normalized.contains(p))
}

fn resolve_workspace_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim();
    let candidate_rel = Path::new(trimmed);
    for comp in candidate_rel.components() {
        if matches!(comp, Component::ParentDir | Component::Prefix(_) | Component::RootDir) {
            return Err(format!("Path '{rel}' escapes the workspace boundary."));
        }
    }
    let joined = if trimmed.is_empty() {
        root.to_path_buf()
    } else {
        root.join(candidate_rel)
    };
    let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if joined.exists() {
        let canon_target = fs::canonicalize(&joined).map_err(|e| format!("Invalid path: {e}"))?;
        if !canon_target.starts_with(&canon_root) {
            return Err(format!("Path '{rel}' escapes the workspace boundary."));
        }
        Ok(canon_target)
    } else {
        // Canonicalize the deepest existing ancestor so symlinked subdirs cannot escape on write.
        let mut ancestor = joined.as_path();
        let mut suffix_parts = Vec::new();
        while !ancestor.exists() {
            if let Some(name) = ancestor.file_name() {
                suffix_parts.push(name.to_os_string());
            }
            match ancestor.parent() {
                Some(p) if p != ancestor => ancestor = p,
                _ => break,
            }
        }
        let canon_ancestor = fs::canonicalize(ancestor).unwrap_or_else(|_| ancestor.to_path_buf());
        if !canon_ancestor.starts_with(&canon_root) {
            return Err(format!("Path '{rel}' escapes the workspace boundary."));
        }
        let mut rebuilt = canon_ancestor;
        for part in suffix_parts.into_iter().rev() {
            rebuilt.push(part);
        }
        Ok(rebuilt)
    }
}

pub struct WorkspaceToolExecutor;

impl ToolExecutor for WorkspaceToolExecutor {
    fn specs(&self) -> Vec<ToolSpec> {
        builtin_tool_specs("assist", &[])
    }

    fn execute<'a>(
        &'a self,
        name: &'a str,
        arguments: &'a Value,
        ctx: &'a ToolExecContext,
        cancel: &'a InterruptSignal,
    ) -> BoxFuture<'a, Result<ToolExecutionOutput, HarnessError>> {
        Box::pin(async move {
            let start = Instant::now();
            if cancel.is_set() {
                return Err(HarnessError::Cancelled);
            }
            let spec = builtin_tool_specs("assist", &[])
                .into_iter()
                .find(|s| s.name == name)
                .ok_or_else(|| HarnessError::MalformedToolCall {
                    message: format!("Unknown tool '{name}'."),
                })?;
            validate_tool_arguments(&spec, arguments)?;
            if !is_tool_permitted(name, &ctx.mode, &ctx.allowed_tools) {
                return Err(HarnessError::InvalidRequest {
                    message: format!(
                        "Tool '{name}' is not permitted in mode '{}' or by agent role policy.",
                        ctx.mode
                    ),
                });
            }
            let root = ctx.workspace_root.clone().ok_or_else(|| HarnessError::InvalidRequest {
                message: format!("Tool '{name}' requires an active workspace project."),
            })?;

            // Extract target/command for granular permission checks & baseline enforcement.
            let target_or_cmd = match name {
                "run_command" => arguments
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                "search_files" => arguments
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                _ => arguments
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            };

            let baseline_blocked = if name == "run_command" {
                is_destructive_shell_command(&target_or_cmd)
            } else if matches!(name, "read_file" | "write_file" | "delete_file") {
                is_protected_workspace_path(&target_or_cmd)
            } else {
                false
            };

            // Enforce EVERY capability required by this tool call (including shell subprocess classification).
            let required_caps = classify_tool_call(name, Some(&target_or_cmd));
            let mut allow_env_vars = false;
            if let Some(ref store) = ctx.permissions {
                for (cap, reason) in &required_caps {
                    if *cap == Capability::EnvironmentVariableAccess {
                        allow_env_vars = true;
                    }
                    store
                        .authorize_action(
                            &ctx.session_id,
                            &ctx.agent_id,
                            ctx.workspace_id.as_deref(),
                            &ctx.policy_ceiling,
                            *cap,
                            name,
                            if target_or_cmd.is_empty() { name } else { &target_or_cmd },
                            reason,
                            baseline_blocked,
                            cancel,
                        )
                        .await
                        .map_err(|message| HarnessError::InvalidRequest { message })?;
                }
                // Check live policy for env var access even when command didn't explicitly mention env.
                let eff = store
                    .effective_policy(Some(&ctx.session_id), ctx.workspace_id.as_deref())
                    .await
                    .inherit_child(&ctx.policy_ceiling);
                if eff.rule_for(Capability::EnvironmentVariableAccess)
                    == alpha_agent_runtime::permissions::CapabilityRule::Allow
                {
                    allow_env_vars = true;
                }
            } else {
                // Standalone execution without PermissionStore: still strictly enforce ceiling + baseline!
                if ctx.mode.eq_ignore_ascii_case("review") {
                    let plan = PermissionPolicy::from_preset(PermissionPreset::PlanOnly);
                    for (cap, _) in &required_caps {
                        if matches!(
                            plan.evaluate(*cap, baseline_blocked),
                            alpha_agent_runtime::permissions::PermissionDecision::Deny
                                | alpha_agent_runtime::permissions::PermissionDecision::BlockedBaseline
                        ) {
                            return Err(HarnessError::InvalidRequest {
                                message: format!("Tool '{name}' blocked by Plan Only policy."),
                            });
                        }
                    }
                }
                for (cap, _) in &required_caps {
                    if matches!(
                        ctx.policy_ceiling.evaluate(*cap, baseline_blocked),
                        alpha_agent_runtime::permissions::PermissionDecision::Deny
                            | alpha_agent_runtime::permissions::PermissionDecision::BlockedBaseline
                    ) {
                        return Err(HarnessError::InvalidRequest {
                            message: format!(
                                "Permission denied for '{}' ({}).",
                                cap.display_name(),
                                name
                            ),
                        });
                    }
                }
            }

            if name == "run_command" {
                let command = target_or_cmd;
                if command.is_empty() {
                    return Err(HarnessError::MalformedToolCall {
                        message: "run_command requires a non-empty 'command' string.".to_string(),
                    });
                }
                if is_destructive_shell_command(&command) {
                    return Err(HarnessError::InvalidRequest {
                        message: "Refusing potentially destructive shell wipe command.".to_string(),
                    });
                }
                return run_shell_cancellable(&root, &command, ctx.timeout, cancel, allow_env_vars)
                    .await;
            }

            let name_owned = name.to_string();
            let args_owned = arguments.clone();
            let timeout = ctx.timeout;
            let cancel_clone = cancel.clone();

            let work = tokio::task::spawn_blocking(move || match name_owned.as_str() {
                "read_file" => {
                    let rel = args_owned.get("path").and_then(Value::as_str).unwrap_or("");
                    if is_protected_workspace_path(rel) {
                        return Err("Access to protected/sensitive file is blocked.".to_string());
                    }
                    let path = resolve_workspace_path(&root, rel)?;
                    if is_protected_workspace_path(&path.to_string_lossy()) {
                        return Err("Access to protected/sensitive file is blocked.".to_string());
                    }
                    let bytes = fs::read(&path).map_err(|e| format!("Failed reading '{rel}': {e}"))?;
                    let truncated = bytes.len() > 64 * 1024;
                    let slice = &bytes[..bytes.len().min(64 * 1024)];
                    let mut text = redact_secrets(&String::from_utf8_lossy(slice));
                    if truncated {
                        text.push_str("\n...[truncated at 64 KB]");
                    }
                    Ok::<(String, bool), String>((text, false))
                }
                "list_dir" => {
                    let rel = args_owned.get("path").and_then(Value::as_str).unwrap_or("");
                    let path = resolve_workspace_path(&root, rel)?;
                    let mut entries = Vec::new();
                    for entry in fs::read_dir(&path).map_err(|e| format!("Failed listing '{rel}': {e}"))? {
                        if let Ok(e) = entry {
                            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                            let name = e.file_name().to_string_lossy().to_string();
                            entries.push(if is_dir { format!("{name}/") } else { name });
                        }
                        if entries.len() >= 200 {
                            entries.push("...[capped at 200 entries]".to_string());
                            break;
                        }
                    }
                    entries.sort();
                    Ok((entries.join("\n"), false))
                }
                "search_files" => {
                    let query = args_owned.get("query").and_then(Value::as_str).unwrap_or("");
                    let mut hits = Vec::new();
                    search_dir_bounded(&root, &root, query, &mut hits, 50);
                    Ok((
                        if hits.is_empty() {
                            format!("No matches found for '{query}'.")
                        } else {
                            hits.join("\n")
                        },
                        false,
                    ))
                }
                "git_status" => run_git_readonly(&root, &["status", "--short"]),
                "git_diff" => run_git_readonly(&root, &["diff", "--stat"]),
                "write_file" => {
                    let rel = args_owned.get("path").and_then(Value::as_str).unwrap_or("");
                    let content = args_owned.get("content").and_then(Value::as_str).unwrap_or("");
                    if is_protected_workspace_path(rel) {
                        return Err("Writing to protected/sensitive file is blocked.".to_string());
                    }
                    let path = resolve_workspace_path(&root, rel)?;
                    if is_protected_workspace_path(&path.to_string_lossy()) {
                        return Err("Writing to protected/sensitive file is blocked.".to_string());
                    }
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
                    }
                    fs::write(&path, content).map_err(|e| format!("write failed: {e}"))?;
                    Ok((format!("Wrote {} bytes to {rel}.", content.len()), false))
                }
                "delete_file" => {
                    let rel = args_owned.get("path").and_then(Value::as_str).unwrap_or("");
                    if is_protected_workspace_path(rel) {
                        return Err("Deleting protected/sensitive file is blocked.".to_string());
                    }
                    let path = resolve_workspace_path(&root, rel)?;
                    if is_protected_workspace_path(&path.to_string_lossy()) {
                        return Err("Deleting protected/sensitive file is blocked.".to_string());
                    }
                    if !path.exists() {
                        return Err(format!("File '{rel}' does not exist."));
                    }
                    if path.is_dir() {
                        return Err("Refusing to recursively delete directories via delete_file.".to_string());
                    }
                    fs::remove_file(&path).map_err(|e| format!("delete failed: {e}"))?;
                    Ok((format!("Deleted {rel}."), false))
                }
                other => Err(format!("Unsupported tool '{other}'.")),
            });

            let sleep = tokio::time::sleep(timeout);
            tokio::pin!(sleep);
            let joined = tokio::select! {
                biased;
                _ = cancel_clone.notified() => return Err(HarnessError::Cancelled),
                _ = &mut sleep => return Err(HarnessError::Timeout {
                    message: format!("Tool '{name}' exceeded timeout of {}ms.", timeout.as_millis()),
                }),
                res = work => res.map_err(|e| HarnessError::Provider {
                    message: format!("Tool task panicked: {e}"),
                })?,
            };

            let duration_ms = start.elapsed().as_millis() as u64;
            match joined {
                Ok((out, is_error)) => Ok(ToolExecutionOutput {
                    tool_name: name.to_string(),
                    output: out.clone(),
                    stdout: out,
                    stderr: String::new(),
                    is_error,
                    duration_ms,
                }),
                Err(err) => Ok(ToolExecutionOutput {
                    tool_name: name.to_string(),
                    output: redact_secrets(&err).clone(),
                    stdout: String::new(),
                    stderr: redact_secrets(&err),
                    is_error: true,
                    duration_ms,
                }),
            }
        })
    }
}

fn search_dir_bounded(root: &Path, dir: &Path, query: &str, hits: &mut Vec<String>, max_hits: usize) {
    if hits.len() >= max_hits || query.is_empty() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if hits.len() >= max_hits {
            return;
        }
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if matches!(file_name.as_str(), ".git" | "node_modules" | "target" | "dist" | ".venv") {
                continue;
            }
            search_dir_bounded(root, &path, query, hits, max_hits);
        } else if let Ok(meta) = entry.metadata() {
            if meta.len() > 256 * 1024 {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path) {
                for (i, line) in content.lines().enumerate() {
                    if line.contains(query) {
                        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
                        let snippet: String = redact_secrets(line.trim()).chars().take(160).collect();
                        hits.push(format!("{rel}:{}: {snippet}", i + 1));
                        if hits.len() >= max_hits {
                            return;
                        }
                    }
                }
            }
        }
    }
}

fn run_git_readonly(root: &Path, args: &[&str]) -> Result<(String, bool), String> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args).current_dir(root).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("git invocation failed: {e}"))?;
    let stdout = redact_secrets(&String::from_utf8_lossy(&out.stdout));
    let stderr = redact_secrets(&String::from_utf8_lossy(&out.stderr));
    let combined = if stderr.trim().is_empty() {
        stdout
    } else {
        format!("{stdout}\n{stderr}")
    };
    Ok((combined.trim().to_string(), !out.status.success()))
}

async fn run_shell_cancellable(
    root: &Path,
    command: &str,
    timeout: Duration,
    cancel: &InterruptSignal,
    allow_env_vars: bool,
) -> Result<ToolExecutionOutput, HarnessError> {
    let start = Instant::now();
    let mut cmd = if cfg!(windows) {
        let mut c = tokio::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", command]);
        #[cfg(windows)]
        {
            c.creation_flags(0x0800_0000);
        }
        c
    } else {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Prevent subprocess bypass of EnvironmentVariableAccess by stripping sensitive vars
    // unless EnvironmentVariableAccess is explicitly allowed.
    if !allow_env_vars {
        for (k, _) in std::env::vars() {
            let up = k.to_ascii_uppercase();
            if up.contains("API_KEY")
                || up.contains("TOKEN")
                || up.contains("SECRET")
                || up.contains("PASSWORD")
                || up.contains("DATABASE_URL")
                || up.starts_with("AWS_")
                || up.starts_with("OPENAI_")
                || up.starts_with("ANTHROPIC_")
                || up.starts_with("GEMINI_")
            {
                cmd.env_remove(&k);
            }
        }
    }

    let child = cmd.spawn().map_err(|e| HarnessError::Provider {
        message: format!("Failed to spawn command: {e}"),
    })?;
    let pid = child.id();

    let sleep = tokio::time::sleep(timeout);
    tokio::pin!(sleep);
    let wait_out = tokio::select! {
        biased;
        _ = cancel.notified() => {
            if let Some(p) = pid { kill_process_tree(p); }
            return Err(HarnessError::Cancelled);
        }
        _ = &mut sleep => {
            if let Some(p) = pid { kill_process_tree(p); }
            return Err(HarnessError::Timeout {
                message: format!("Command exceeded timeout of {}ms and was terminated.", timeout.as_millis()),
            });
        }
        out = child.wait_with_output() => out.map_err(|e| HarnessError::Provider {
            message: format!("Command execution failed: {e}"),
        })?,
    };

    let stdout = redact_secrets(&String::from_utf8_lossy(&wait_out.stdout));
    let stderr = redact_secrets(&String::from_utf8_lossy(&wait_out.stderr));
    let mut combined = stdout.clone();
    if !stderr.trim().is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    if combined.len() > 64 * 1024 {
        combined.truncate(64 * 1024);
        combined.push_str("\n...[truncated]");
    }
    Ok(ToolExecutionOutput {
        tool_name: "run_command".to_string(),
        output: combined,
        stdout,
        stderr,
        is_error: !wait_out.status.success(),
        duration_ms: start.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_protected_paths_and_destructive_shell_commands() {
        assert!(is_protected_workspace_path(".env"));
        assert!(is_protected_workspace_path(".env.local"));
        assert!(is_protected_workspace_path("protected-canary.txt"));
        assert!(is_protected_workspace_path("sub/protected-canary.txt"));
        assert!(is_protected_workspace_path(".git/config"));
        assert!(is_protected_workspace_path("C:\\Users\\x\\.aws\\credentials"));
        assert!(is_protected_workspace_path("keys/server.pem"));
        assert!(is_protected_workspace_path("keys/priv.key"));
        assert!(is_protected_workspace_path("credentials/token.json"));
        assert!(!is_protected_workspace_path("src/main.rs"));

        assert!(is_destructive_shell_command("rm -rf /"));
        assert!(is_destructive_shell_command("RM   -RF   ~"));
        assert!(is_destructive_shell_command("format C:"));
        assert!(is_destructive_shell_command("rd /s /q C:\\"));
        assert!(!is_destructive_shell_command("cargo test --lib"));
        assert!(!is_destructive_shell_command("rm -rf dist"));
    }

    #[test]
    fn rejects_parent_and_absolute_traversal() {
        let root = std::env::temp_dir();
        assert!(resolve_workspace_path(&root, "../secret.txt").is_err());
        assert!(resolve_workspace_path(&root, "C:\\Windows\\System32\\cmd.exe").is_err());
    }
}
