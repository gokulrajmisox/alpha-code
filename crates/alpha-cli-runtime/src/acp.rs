//! Shared ACP/CLI protocol helpers, Windows shim resolution, secret redaction,
//! version probing, auth-state detection, and process-tree termination.
//!
//! Strictly `#![forbid(unsafe_code)]`. Never reads or logs credential contents.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliModelDescriptor {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliAuthState {
    Authenticated,
    Unauthenticated,
    Unknown,
}

impl Default for CliAuthState {
    fn default() -> Self {
        Self::Unknown
    }
}

/// Redact common credential patterns so errors and logs never expose tokens.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for prefix in [
        "Bearer ",
        "bearer ",
        "sk-",
        "ghp_",
        "gho_",
        "github_pat_",
        "AIza",
        "fgd_",
        "fga_",
        "xoxb-",
        "xoxp-",
    ] {
        let mut search_from = 0;
        while let Some(rel) = out[search_from..].find(prefix) {
            let start = search_from + rel + prefix.len();
            let end = out[start..]
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']')
                })
                .map(|off| start + off)
                .unwrap_or(out.len());
            if end > start {
                out.replace_range(start..end, "[REDACTED]");
                search_from = start + "[REDACTED]".len();
            } else {
                search_from = start;
            }
        }
    }
    for env_key in [
        "KIRO_API_KEY=",
        "OPENAI_API_KEY=",
        "ANTHROPIC_API_KEY=",
        "GEMINI_API_KEY=",
        "OPENROUTER_API_KEY=",
        "KILO_API_KEY=",
        "KIMI_API_KEY=",
        "MOONSHOT_API_KEY=",
    ] {
        if let Some(pos) = out.find(env_key) {
            let start = pos + env_key.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';'))
                .map(|off| start + off)
                .unwrap_or(out.len());
            if end > start {
                out.replace_range(start..end, "[REDACTED]");
            }
        }
    }
    out
}

/// Parse an npm `.cmd` wrapper on Windows to invoke `node.exe <script>` or the
/// underlying `.exe` directly without going through `cmd.exe`, eliminating
/// quoting/injection bugs, multi-line prompt truncation, and orphaned children.
pub fn resolve_shim_target(exe: &Path) -> (PathBuf, Vec<String>) {
    let ext = exe
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if cfg!(windows) && matches!(ext.as_str(), "cmd" | "bat") {
        if let Ok(content) = std::fs::read_to_string(exe) {
            if let Some(dir) = exe.parent() {
                if let Some((prog, prefix_args)) = parse_windows_cmd_shim(&content, dir) {
                    return (prog, prefix_args);
                }
            }
        }
    }

    (exe.to_path_buf(), Vec::new())
}

/// Pure parser for npm-generated `.cmd` shims (`"%_prog%" "%dp0%\..." %*` or
/// `"%dp0%\...\foo.exe" %*`). Separated for deterministic unit testing.
pub fn parse_windows_cmd_shim(content: &str, shim_dir: &Path) -> Option<(PathBuf, Vec<String>)> {
    let last_exec = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.contains("%*"))
        .last()?;

    // Strip npm's `endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & ` prefix.
    let exec_part = last_exec
        .rsplit(" & ")
        .next()
        .unwrap_or(last_exec)
        .trim();

    let quoted: Vec<String> = extract_quoted_segments(exec_part);
    if quoted.is_empty() {
        return None;
    }

    let expand_dp0 = |raw: &str| -> PathBuf {
        let cleaned = raw
            .replace("%dp0%\\", "")
            .replace("%dp0%/", "")
            .replace("%dp0%", "");
        let normalized = cleaned.replace('/', "\\");
        let joined = shim_dir.join(normalized.trim_start_matches(['\\', '/']));
        if joined.exists() {
            joined
        } else {
            PathBuf::from(raw.replace("%dp0%", &shim_dir.to_string_lossy()))
        }
    };

    if quoted.len() >= 2 && quoted[0].eq_ignore_ascii_case("%_prog%") {
        let script = expand_dp0(&quoted[1]);
        if script.is_file() {
            let local_node = shim_dir.join("node.exe");
            let node_bin = if local_node.is_file() {
                local_node
            } else {
                find_on_path("node.exe").unwrap_or_else(|| PathBuf::from("node"))
            };
            return Some((node_bin, vec![script.to_string_lossy().into_owned()]));
        }
    }

    let first = expand_dp0(&quoted[0]);
    if first.is_file() {
        let mut extra = Vec::new();
        for seg in quoted.iter().skip(1) {
            if !seg.contains("%*") {
                extra.push(seg.clone());
            }
        }
        return Some((first, extra));
    }

    None
}

fn extract_quoted_segments(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            let mut seg = String::new();
            for inner in chars.by_ref() {
                if inner == '"' {
                    break;
                }
                seg.push(inner);
            }
            if !seg.is_empty() {
                out.push(seg);
            }
        }
    }
    out
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Construct a Windows-safe `std::process::Command` with `CREATE_NO_WINDOW`,
/// direct shim resolution, proper working directory, and piped stdio.
pub fn build_std_cli_command(exe: &Path, args: &[&str], cwd: &Path) -> Command {
    let (program, prefix_args) = resolve_shim_target(exe);
    let ext = program
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let mut cmd = if cfg!(windows) && matches!(ext.as_str(), "cmd" | "bat") {
        let mut c = Command::new("cmd.exe");
        c.args(["/D", "/S", "/C"]).arg(&program);
        for a in &prefix_args {
            c.arg(a);
        }
        for a in args {
            c.arg(a);
        }
        c
    } else if cfg!(windows) && ext == "ps1" {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&program);
        for a in &prefix_args {
            c.arg(a);
        }
        for a in args {
            c.arg(a);
        }
        c
    } else {
        let mut c = Command::new(&program);
        for a in &prefix_args {
            c.arg(a);
        }
        for a in args {
            c.arg(a);
        }
        c
    };

    if cwd.is_dir() {
        cmd.current_dir(cwd);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    cmd
}

/// Terminate a child process and all of its descendants cleanly (zero `unsafe`).
pub fn kill_process_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Run a quick CLI subcommand with a strict wall-clock timeout and kill on timeout.
pub fn run_quick_cli_probe(exe: &Path, args: &[&str], timeout: Duration) -> Result<(bool, String, String), String> {
    let cwd = std::env::temp_dir();
    let mut cmd = build_std_cli_command(exe, args, &cwd);
    cmd.stdin(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("spawn failed: {e}"))?;
    let pid = child.id();

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out_s = String::new();
                let mut err_s = String::new();
                if let Some(mut s) = child.stdout.take() {
                    use std::io::Read;
                    let _ = s.read_to_string(&mut out_s);
                }
                if let Some(mut s) = child.stderr.take() {
                    use std::io::Read;
                    let _ = s.read_to_string(&mut err_s);
                }
                return Ok((status.success(), redact_secrets(&out_s), redact_secrets(&err_s)));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    kill_process_tree(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("probe timed out".to_string());
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => {
                kill_process_tree(pid);
                return Err(format!("wait failed: {e}"));
            }
        }
    }
}

/// Probe the installed CLI version (`--version`) without exposing secrets.
pub fn probe_cli_version(exe: &Path) -> Option<String> {
    let (ok, stdout, stderr) = run_quick_cli_probe(exe, &["--version"], Duration::from_secs(4)).ok()?;
    if !ok && stdout.trim().is_empty() {
        return None;
    }
    let source = if !stdout.trim().is_empty() { stdout } else { stderr };
    source
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && l.chars().any(|c| c.is_ascii_digit()))
        .map(|l| l.chars().take(64).collect())
}

/// Detect whether a CLI has credentials configured *without* reading or logging tokens.
pub fn detect_cli_auth_state(runtime_id: &str, exe: Option<&Path>) -> (CliAuthState, String) {
    detect_cli_auth_state_inner(runtime_id, exe, true)
}

pub fn detect_cli_auth_state_fast(runtime_id: &str, exe: Option<&Path>) -> (CliAuthState, String) {
    detect_cli_auth_state_inner(runtime_id, exe, false)
}

fn detect_cli_auth_state_inner(
    runtime_id: &str,
    exe: Option<&Path>,
    allow_subprocess: bool,
) -> (CliAuthState, String) {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let local_app = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);

    let file_nonempty = |p: &Path| -> bool {
        p.is_file() && std::fs::metadata(p).map(|m| m.len() > 2).unwrap_or(false)
    };
    let env_set = |k: &str| -> bool {
        std::env::var_os(k).is_some_and(|v| !v.is_empty())
    };

    match runtime_id {
        "kilo" => {
            if env_set("KILO_API_KEY") || env_set("OPENROUTER_API_KEY") {
                return (
                    CliAuthState::Authenticated,
                    "API key configured via environment".to_string(),
                );
            }
            let candidates = [
                home.as_ref().map(|h| h.join(".local").join("share").join("kilo").join("auth.json")),
                home.as_ref().map(|h| h.join(".config").join("kilo").join("auth.json")),
                home.as_ref().map(|h| h.join(".kilo").join("auth.json")),
                appdata.as_ref().map(|a| a.join("kilo").join("auth.json")),
                local_app.as_ref().map(|l| l.join("kilo").join("auth.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "Local Kilo auth detected".to_string())
            } else if exe.is_some() {
                (
                    CliAuthState::Unknown,
                    "No local Kilo credential file found — ACP free/session models may still respond; run `kilo auth login` to unlock account models".to_string(),
                )
            } else {
                (CliAuthState::Unauthenticated, "Not installed".to_string())
            }
        }
        "kimi" => {
            if env_set("KIMI_API_KEY") || env_set("MOONSHOT_API_KEY") {
                return (
                    CliAuthState::Authenticated,
                    "API key configured via environment".to_string(),
                );
            }
            let candidates = [
                home.as_ref().map(|h| h.join(".kimi").join("credentials.json")),
                home.as_ref().map(|h| h.join(".kimi").join("auth.json")),
                home.as_ref().map(|h| h.join(".kimi-code").join("auth.json")),
                home.as_ref().map(|h| h.join(".config").join("kimi").join("auth.json")),
                appdata.as_ref().map(|a| a.join("kimi").join("auth.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "Local Kimi credentials detected".to_string())
            } else if exe.is_some() {
                (
                    CliAuthState::Unauthenticated,
                    "Authentication required — run `kimi login` in your terminal".to_string(),
                )
            } else {
                (CliAuthState::Unauthenticated, "Not installed".to_string())
            }
        }
        "kiro" => {
            if env_set("KIRO_API_KEY") {
                return (
                    CliAuthState::Authenticated,
                    "KIRO_API_KEY configured via environment".to_string(),
                );
            }
            let Some(bin) = exe else {
                return (CliAuthState::Unauthenticated, "Not installed".to_string());
            };
            if !allow_subprocess {
                let kiro_dir = home.as_ref().map(|h| h.join(".kiro")).filter(|p| p.exists());
                return if kiro_dir.is_some() {
                    (CliAuthState::Unknown, "Installed — run `kiro-cli login` if not signed in".to_string())
                } else {
                    (CliAuthState::Unauthenticated, "Not logged in — run `kiro-cli login` or set KIRO_API_KEY".to_string())
                };
            }
            match run_quick_cli_probe(bin, &["chat", "--list-models", "--format", "json"], Duration::from_secs(5)) {
                Ok((true, stdout, _)) if !stdout.trim().is_empty() => (
                    CliAuthState::Authenticated,
                    "Authenticated via Kiro CLI".to_string(),
                ),
                Ok((_, stdout, stderr)) => {
                    let msg = format!("{stderr} {stdout}").to_ascii_lowercase();
                    if msg.contains("not logged in")
                        || msg.contains("login")
                        || msg.contains("unauthorized")
                        || msg.contains("api_key")
                    {
                        (
                            CliAuthState::Unauthenticated,
                            "Not logged in — run `kiro-cli login` or set KIRO_API_KEY".to_string(),
                        )
                    } else {
                        (CliAuthState::Unknown, "Auth status could not be confirmed".to_string())
                    }
                }
                Err(_) => (CliAuthState::Unknown, "Auth probe timed out".to_string()),
            }
        }
        "antigravity" => {
            let candidates = [
                home.as_ref().map(|h| h.join(".gemini").join("antigravity")),
                local_app.as_ref().map(|l| l.join("antigravity")),
                appdata.as_ref().map(|a| a.join("antigravity")),
            ];
            if exe.is_some() && candidates.into_iter().flatten().any(|p| p.exists()) {
                (CliAuthState::Authenticated, "Antigravity CLI session directory present".to_string())
            } else if exe.is_some() {
                (CliAuthState::Unknown, "Installed — run `agy acp --login` if prompted".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Not installed".to_string())
            }
        }
        "copilot" => {
            let candidates = [
                home.as_ref().map(|h| h.join(".config").join("github-copilot").join("hosts.json")),
                home.as_ref().map(|h| h.join(".config").join("github-copilot").join("apps.json")),
                home.as_ref().map(|h| h.join(".alpha").join("copilot-auth.json")),
                local_app.as_ref().map(|l| l.join("github-copilot").join("hosts.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "GitHub Copilot credentials detected".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Run `alpha login --provider copilot`".to_string())
            }
        }
        "openai" | "codex" => {
            if env_set("OPENAI_API_KEY") {
                return (CliAuthState::Authenticated, "OPENAI_API_KEY configured".to_string());
            }
            let candidates = [
                home.as_ref().map(|h| h.join(".codex").join("auth.json")),
                home.as_ref().map(|h| h.join(".alpha").join("openai-auth.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "OAuth credentials detected".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Run `codex login` or `alpha login --provider openai`".to_string())
            }
        }
        "claude" => {
            if env_set("ANTHROPIC_API_KEY") {
                return (CliAuthState::Authenticated, "ANTHROPIC_API_KEY configured".to_string());
            }
            let candidates = [
                home.as_ref().map(|h| h.join(".claude").join(".credentials.json")),
                home.as_ref().map(|h| h.join(".alpha").join("auth.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "Claude credentials detected".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Run `claude` login or `alpha login --provider claude`".to_string())
            }
        }
        "opencode" => {
            let candidates = [
                home.as_ref().map(|h| h.join(".local").join("share").join("opencode").join("auth.json")),
                home.as_ref().map(|h| h.join(".config").join("opencode").join("auth.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "OpenCode credentials detected".to_string())
            } else if exe.is_some() {
                (CliAuthState::Unknown, "Run `opencode auth login` if prompted".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Not installed".to_string())
            }
        }
        "gemini" => {
            if env_set("GEMINI_API_KEY") || env_set("GOOGLE_API_KEY") {
                return (CliAuthState::Authenticated, "Gemini API key configured".to_string());
            }
            let candidates = [
                home.as_ref().map(|h| h.join(".gemini").join("oauth_creds.json")),
            ];
            if candidates.into_iter().flatten().any(|p| file_nonempty(&p)) {
                (CliAuthState::Authenticated, "Gemini OAuth credentials detected".to_string())
            } else if exe.is_some() {
                (CliAuthState::Unknown, "Run `gemini` once to sign in or set GEMINI_API_KEY".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Not installed".to_string())
            }
        }
        _ => {
            if exe.is_some() {
                (CliAuthState::Unknown, "Installed".to_string())
            } else {
                (CliAuthState::Unauthenticated, "Not installed".to_string())
            }
        }
    }
}

/// Parse both ACP `session/new` catalog shapes (`models.availableModels` and
/// `configOptions` with optional nested groups). Never fabricates model IDs.
pub fn parse_acp_catalog(result: &Value) -> (Vec<CliModelDescriptor>, Option<String>) {
    let mut models = Vec::new();
    let mut default_id: Option<String> = None;

    if let Some(mobj) = result.get("models") {
        default_id = mobj
            .get("currentModelId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(arr) = mobj.get("availableModels").and_then(Value::as_array) {
            for item in arr {
                let Some(id) = item
                    .get("modelId")
                    .or_else(|| item.get("id"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if models.iter().any(|m: &CliModelDescriptor| m.id == id) {
                    continue;
                }
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(id)
                    .to_string();
                models.push(CliModelDescriptor {
                    id: id.to_string(),
                    name,
                    is_default: default_id.as_deref() == Some(id),
                });
            }
        }
    }

    if let Some(opts) = result.get("configOptions").and_then(Value::as_array) {
        for opt in opts {
            if opt.get("category").and_then(Value::as_str) == Some("model")
                || opt.get("id").and_then(Value::as_str) == Some("model")
            {
                if default_id.is_none() {
                    default_id = opt
                        .get("currentValue")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                }
                if let Some(choices) = opt.get("options").and_then(Value::as_array) {
                    fn collect(
                        choices: &[Value],
                        default_id: &Option<String>,
                        out: &mut Vec<CliModelDescriptor>,
                    ) {
                        for c in choices {
                            if let Some(sub) = c.get("options").and_then(Value::as_array) {
                                collect(sub, default_id, out);
                            } else if let Some(val) = c
                                .get("value")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                            {
                                if !out.iter().any(|m| m.id == val) {
                                    out.push(CliModelDescriptor {
                                        id: val.to_string(),
                                        name: c
                                            .get("name")
                                            .and_then(Value::as_str)
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(val)
                                            .to_string(),
                                        is_default: default_id.as_deref() == Some(val),
                                    });
                                }
                            }
                        }
                    }
                    collect(choices, &default_id, &mut models);
                }
            }
        }
    }

    (models, default_id)
}

/// Extract text content from an ACP `session/update` notification payload.
pub fn extract_acp_text(update: &Value) -> Option<String> {
    let content = &update["content"];
    if content["type"] == "text" {
        if let Some(s) = content["text"].as_str() {
            return Some(s.to_owned());
        }
    }
    if let Some(s) = content.as_str() {
        return Some(s.to_owned());
    }
    if let Some(arr) = content.as_array() {
        let joined: String = arr
            .iter()
            .filter_map(|b| {
                if b["type"] == "text" {
                    b["text"].as_str()
                } else {
                    b.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join("");
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    update["text"].as_str().map(str::to_owned)
}

/// Parse `kiro-cli chat --list-models --format json` output safely.
pub fn parse_kiro_models_json(raw: &str) -> (Vec<CliModelDescriptor>, Option<String>) {
    let Ok(val) = serde_json::from_str::<Value>(raw.trim()) else {
        return (Vec::new(), None);
    };
    let arr = val
        .as_array()
        .or_else(|| val.get("models").and_then(Value::as_array))
        .or_else(|| val.get("data").and_then(Value::as_array));
    let Some(items) = arr else {
        return (Vec::new(), None);
    };
    let default_hint = val
        .get("defaultModel")
        .or_else(|| val.get("default_model"))
        .or_else(|| val.get("current"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let mut models = Vec::new();
    for item in items {
        if let Some(s) = item.as_str().filter(|s| !s.trim().is_empty()) {
            models.push(CliModelDescriptor {
                id: s.trim().to_string(),
                name: s.trim().to_string(),
                is_default: default_hint.as_deref() == Some(s.trim()),
            });
        } else if let Some(id) = item
            .get("id")
            .or_else(|| item.get("modelId"))
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            let name = item
                .get("displayName")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(id);
            let is_def = item
                .get("isDefault")
                .or_else(|| item.get("default"))
                .and_then(Value::as_bool)
                .unwrap_or_else(|| default_hint.as_deref() == Some(id));
            if !models.iter().any(|m: &CliModelDescriptor| m.id == id) {
                models.push(CliModelDescriptor {
                    id: id.to_string(),
                    name: name.to_string(),
                    is_default: is_def,
                });
            }
        }
    }
    let resolved_default = default_hint.or_else(|| models.iter().find(|m| m.is_default).map(|m| m.id.clone()));
    (models, resolved_default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_common_secret_tokens() {
        let raw = "Error Authorization: Bearer secret12345 key=sk-abc999 and KIRO_API_KEY=tok777";
        let clean = redact_secrets(raw);
        assert!(!clean.contains("secret12345"));
        assert!(!clean.contains("abc999"));
        assert!(!clean.contains("tok777"));
        assert!(clean.contains("[REDACTED]"));
    }

    #[test]
    fn parses_windows_npm_cmd_shims_without_shell() {
        let tmp = std::env::temp_dir().join(format!("alpha-shim-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let script = tmp.join("node_modules").join("@kilocode").join("cli").join("bin").join("kilo");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, b"// js").unwrap();

        let shim = "@ECHO off\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@kilocode\\cli\\bin\\kilo\" %*\r\n";
        let parsed = parse_windows_cmd_shim(shim, &tmp).expect("shim parsed");
        assert_eq!(parsed.1.len(), 1);
        assert!(parsed.1[0].ends_with("kilo"));

        let exe_target = tmp.join("node_modules").join("opencode-ai").join("bin").join("opencode.exe");
        std::fs::create_dir_all(exe_target.parent().unwrap()).unwrap();
        std::fs::write(&exe_target, b"exe").unwrap();
        let exe_shim = "@ECHO off\r\n\"%dp0%\\node_modules\\opencode-ai\\bin\\opencode.exe\"   %*\r\n";
        let parsed_exe = parse_windows_cmd_shim(exe_shim, &tmp).expect("exe shim parsed");
        assert_eq!(parsed_exe.0, exe_target);
        assert!(parsed_exe.1.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_acp_and_kiro_model_catalogs() {
        let acp_grouped = serde_json::json!({
            "configOptions": [{
                "id": "model",
                "category": "model",
                "currentValue": "kilo/google/gemini-3-pro",
                "options": [
                    { "group": "Google", "options": [{ "value": "kilo/google/gemini-3-pro", "name": "Gemini 3 Pro" }] },
                    { "value": "kilo/anthropic/claude-sonnet", "name": "Claude Sonnet" }
                ]
            }]
        });
        let (m, d) = parse_acp_catalog(&acp_grouped);
        assert_eq!(d.as_deref(), Some("kilo/google/gemini-3-pro"));
        assert_eq!(m.len(), 2);
        assert!(m[0].is_default);

        let kiro_raw = r#"{"models":[{"id":"claude-sonnet-4","displayName":"Claude Sonnet 4","isDefault":true},{"id":"auto","displayName":"Auto"}]}"#;
        let (km, kd) = parse_kiro_models_json(kiro_raw);
        assert_eq!(km.len(), 2);
        assert_eq!(kd.as_deref(), Some("claude-sonnet-4"));
    }
}
