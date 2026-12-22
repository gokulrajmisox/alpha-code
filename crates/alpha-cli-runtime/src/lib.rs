//! Shared Universal CLI Runtime Registry & Discovery (`#![forbid(unsafe_code)]`).
//!
//! Single source of truth consumed by both `alpha-code-desktop` (Tauri) and
//! workspace crates / `alpha` CLI/TUI without duplicating runtime descriptors,
//! executable discovery, or lifecycle state definitions.
//!
//! Guarantees:
//! - Never fabricates model IDs, executable paths, or authentication status.
//! - Reports exact installation status (`installed: true/false`) and real path.
//! - Never assumes every CLI speaks ACP; each entry records its native protocol.
#![forbid(unsafe_code)]

pub mod acp;
pub use acp::{
    build_std_cli_command, detect_cli_auth_state, detect_cli_auth_state_fast, extract_acp_text,
    kill_process_tree, parse_acp_catalog, parse_kiro_models_json, probe_cli_version,
    redact_secrets, resolve_shim_target, run_quick_cli_probe, CliAuthState, CliModelDescriptor,
};

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CliTier {
    P0,
    P1,
    P2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliProtocol {
    /// Official Agent Client Protocol over JSON-RPC 2.0 stdio (`acp`).
    Acp,
    /// Structured newline-delimited JSON event stream over stdout.
    StreamJson,
    /// Native daemon-backed OAuth provider (`alpha serve`).
    OAuthDaemon,
    /// Non-ACP native CLI invocation (`--print` / `--message` / stdio).
    CliArgs,
}

/// Unified 12-state lifecycle across all CLI runtimes (Desktop + TUI).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliLifecycleState {
    Initializing,
    Connecting,
    Ready,
    Running,
    WaitingForPermission,
    ExecutingTool,
    Streaming,
    Finalizing,
    Completed,
    Interrupted,
    Cancelled,
    Failed,
}

impl CliLifecycleState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Initializing => "initializing",
            Self::Connecting => "connecting",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::WaitingForPermission => "waiting_for_permission",
            Self::ExecutingTool => "executing_tool",
            Self::Streaming => "streaming",
            Self::Finalizing => "finalizing",
            Self::Completed => "completed",
            Self::Interrupted => "interrupted",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Interrupted | Self::Cancelled | Self::Failed
        )
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Initializing
                | Self::Connecting
                | Self::Running
                | Self::WaitingForPermission
                | Self::ExecutingTool
                | Self::Streaming
                | Self::Finalizing
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliRuntimeSpec {
    pub id: String,
    pub display_name: String,
    pub tier: CliTier,
    pub protocol: CliProtocol,
    pub executable_candidates: Vec<String>,
    pub env_override: Option<String>,
    pub daemon_provider_key: Option<String>,
    pub auth_hint: String,
    pub install_hint: String,
    pub supports_session_resume: bool,
    pub supports_streaming: bool,
    pub supports_tool_events: bool,
    pub supports_model_discovery: bool,
    pub supports_reasoning: bool,
    pub supports_tool_execution: bool,
    /// True when the runtime is wired for live execution inside Alpha Code chat.
    pub execution_integrated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliRuntimeDiscovery {
    pub id: String,
    pub display_name: String,
    pub tier: CliTier,
    pub protocol: CliProtocol,
    pub installed: bool,
    pub executable_path: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub auth_state: CliAuthState,
    #[serde(default)]
    pub auth_detail: String,
    pub env_override: Option<String>,
    pub daemon_provider_key: Option<String>,
    pub auth_hint: String,
    pub install_hint: String,
    pub supports_session_resume: bool,
    pub supports_streaming: bool,
    pub supports_tool_events: bool,
    pub supports_model_discovery: bool,
    #[serde(default)]
    pub supports_reasoning: bool,
    #[serde(default)]
    pub supports_tool_execution: bool,
    pub execution_integrated: bool,
    pub status_label: String,
}

/// Extensible canonical registry of P0, P1, and P2 coding-agent CLIs.
pub fn builtin_cli_registry() -> Vec<CliRuntimeSpec> {
    vec![
        // ---- P0: First-class integrations ----
        CliRuntimeSpec {
            id: "antigravity".into(),
            display_name: "Antigravity CLI".into(),
            tier: CliTier::P0,
            protocol: CliProtocol::Acp,
            executable_candidates: vec!["agy.exe".into(), "agy".into()],
            env_override: Some("ALPHA_ANTIGRAVITY_CLI".into()),
            daemon_provider_key: Some("antigravity".into()),
            auth_hint: "Run `agy acp --login` in your terminal".into(),
            install_hint: "Install official Antigravity CLI (`agy`) and ensure it is on PATH".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "copilot".into(),
            display_name: "GitHub Copilot CLI".into(),
            tier: CliTier::P0,
            protocol: CliProtocol::OAuthDaemon,
            executable_candidates: vec!["copilot.exe".into(), "copilot.cmd".into(), "copilot".into()],
            env_override: Some("ALPHA_COPILOT_CLI".into()),
            daemon_provider_key: Some("copilot".into()),
            auth_hint: "Sign in via GitHub Copilot device auth in Settings or `alpha login --provider copilot`".into(),
            install_hint: "Install GitHub Copilot CLI or VS Code Copilot shim".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "codex".into(),
            display_name: "ChatGPT / Codex CLI".into(),
            tier: CliTier::P0,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["codex.exe".into(), "codex.cmd".into(), "codex.ps1".into(), "codex".into()],
            env_override: Some("ALPHA_CODEX_CLI".into()),
            daemon_provider_key: Some("openai".into()),
            auth_hint: "Run `codex login` (standalone CLI) or `alpha login --provider openai` (daemon OAuth)".into(),
            install_hint: "npm install -g @openai/codex".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "kilo".into(),
            display_name: "Kilo Code CLI".into(),
            tier: CliTier::P0,
            protocol: CliProtocol::Acp,
            executable_candidates: vec!["kilocode.exe".into(), "kilocode.cmd".into(), "kilocode".into(), "kilo.exe".into(), "kilo.cmd".into(), "kilo".into()],
            env_override: Some("ALPHA_KILO_CLI".into()),
            daemon_provider_key: Some("kilo".into()),
            auth_hint: "Run `kilo auth login` in your terminal".into(),
            install_hint: "npm install -g @kilocode/cli".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "kimi".into(),
            display_name: "Kimi Code CLI".into(),
            tier: CliTier::P0,
            protocol: CliProtocol::Acp,
            executable_candidates: vec!["kimi.exe".into(), "kimi.cmd".into(), "kimi".into()],
            env_override: Some("ALPHA_KIMI_CLI".into()),
            daemon_provider_key: Some("kimi".into()),
            auth_hint: "Run `kimi login` in your terminal".into(),
            install_hint: "npm install -g @moonshot-ai/kimi-code".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "kiro".into(),
            display_name: "Kiro CLI".into(),
            tier: CliTier::P0,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["kiro-cli.exe".into(), "kiro-cli.cmd".into(), "kiro-cli".into(), "kiro.exe".into(), "kiro.cmd".into(), "kiro".into()],
            env_override: Some("ALPHA_KIRO_CLI".into()),
            daemon_provider_key: Some("kiro".into()),
            auth_hint: "Run `kiro-cli login` or set KIRO_API_KEY".into(),
            install_hint: "Install Kiro CLI and add `kiro-cli` to PATH".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        // ---- P1: Additional integrations ----
        CliRuntimeSpec {
            id: "opencode".into(),
            display_name: "OpenCode".into(),
            tier: CliTier::P1,
            protocol: CliProtocol::Acp,
            executable_candidates: vec!["opencode.exe".into(), "opencode.cmd".into(), "opencode.ps1".into(), "opencode".into()],
            env_override: Some("ALPHA_OPENCODE_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Run `opencode auth login` in your terminal".into(),
            install_hint: "npm install -g opencode-ai".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "gemini".into(),
            display_name: "Gemini CLI".into(),
            tier: CliTier::P1,
            protocol: CliProtocol::StreamJson,
            executable_candidates: vec!["gemini.exe".into(), "gemini.cmd".into(), "gemini.ps1".into(), "gemini".into()],
            env_override: Some("ALPHA_GEMINI_CLI".into()),
            daemon_provider_key: Some("gemini".into()),
            auth_hint: "Run `gemini` once to authenticate or configure GEMINI_API_KEY".into(),
            install_hint: "npm install -g @google/gemini-cli".into(),
            supports_session_resume: false,
            supports_streaming: true,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: true,
            supports_tool_execution: false,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "claude".into(),
            display_name: "Claude Code".into(),
            tier: CliTier::P1,
            protocol: CliProtocol::StreamJson,
            executable_candidates: vec!["claude.exe".into(), "claude.cmd".into(), "claude.ps1".into(), "claude".into()],
            env_override: Some("ALPHA_CLAUDE_CLI".into()),
            daemon_provider_key: Some("claude".into()),
            auth_hint: "Run `claude` login or `alpha login --provider claude`".into(),
            install_hint: "npm install -g @anthropic-ai/claude-code".into(),
            supports_session_resume: true,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: false,
            supports_reasoning: true,
            supports_tool_execution: true,
            execution_integrated: true,
        },
        CliRuntimeSpec {
            id: "cline".into(),
            display_name: "Cline CLI".into(),
            tier: CliTier::P1,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["cline.exe".into(), "cline.cmd".into(), "cline".into()],
            env_override: Some("ALPHA_CLINE_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Configure provider credentials in Cline CLI".into(),
            install_hint: "Install Cline CLI and add `cline` to PATH".into(),
            supports_session_resume: false,
            supports_streaming: false,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "goose".into(),
            display_name: "Goose".into(),
            tier: CliTier::P1,
            protocol: CliProtocol::Acp,
            executable_candidates: vec!["goose.exe".into(), "goose.cmd".into(), "goose".into()],
            env_override: Some("ALPHA_GOOSE_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Run `goose configure`".into(),
            install_hint: "Install Block Goose CLI and add `goose` to PATH".into(),
            supports_session_resume: false,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: true,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "aider".into(),
            display_name: "Aider".into(),
            tier: CliTier::P1,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["aider.exe".into(), "aider.cmd".into(), "aider".into()],
            env_override: Some("ALPHA_AIDER_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Set provider API key env var before running Aider".into(),
            install_hint: "uv tool install aider-chat".into(),
            supports_session_resume: false,
            supports_streaming: false,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        // ---- P2: Expandable integrations ----
        CliRuntimeSpec {
            id: "continue".into(),
            display_name: "Continue CLI".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["cn.exe".into(), "cn.cmd".into(), "cn".into(), "continue".into()],
            env_override: Some("ALPHA_CONTINUE_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Configure Continue CLI authentication".into(),
            install_hint: "npm install -g @continuedev/cli".into(),
            supports_session_resume: false,
            supports_streaming: false,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "roo".into(),
            display_name: "Roo Code CLI".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["roo.exe".into(), "roo.cmd".into(), "roo".into()],
            env_override: Some("ALPHA_ROO_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Configure provider credentials in Roo Code CLI".into(),
            install_hint: "Install Roo Code CLI and add `roo` to PATH".into(),
            supports_session_resume: false,
            supports_streaming: false,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "qwen".into(),
            display_name: "Qwen Code".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::StreamJson,
            executable_candidates: vec!["qwen.exe".into(), "qwen.cmd".into(), "qwen".into()],
            env_override: Some("ALPHA_QWEN_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Authenticate inside Qwen Code CLI".into(),
            install_hint: "npm install -g @qwen-code/qwen-code".into(),
            supports_session_resume: false,
            supports_streaming: true,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "amazonq".into(),
            display_name: "Amazon Q Developer CLI".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::CliArgs,
            executable_candidates: vec!["q.exe".into(), "q.cmd".into(), "q".into()],
            env_override: Some("ALPHA_AMAZONQ_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Run `q login`".into(),
            install_hint: "Install Amazon Q Developer CLI".into(),
            supports_session_resume: false,
            supports_streaming: false,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "cursor-agent".into(),
            display_name: "Cursor Agent CLI".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::StreamJson,
            executable_candidates: vec!["cursor-agent.exe".into(), "cursor-agent.cmd".into(), "cursor-agent".into()],
            env_override: Some("ALPHA_CURSOR_AGENT_CLI".into()),
            daemon_provider_key: Some("cursor".into()),
            auth_hint: "Run `cursor-agent login`".into(),
            install_hint: "Install Cursor Agent CLI and add `cursor-agent` to PATH".into(),
            supports_session_resume: false,
            supports_streaming: true,
            supports_tool_events: false,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        },
        CliRuntimeSpec {
            id: "generic-acp".into(),
            display_name: "Custom ACP Runtime".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::Acp,
            executable_candidates: vec![],
            env_override: Some("ALPHA_CUSTOM_ACP_CLI".into()),
            daemon_provider_key: None,
            auth_hint: "Set ALPHA_CUSTOM_ACP_CLI to any ACP-compliant executable".into(),
            install_hint: "Point ALPHA_CUSTOM_ACP_CLI to your custom ACP binary".into(),
            supports_session_resume: false,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: true,
            supports_reasoning: false,
            supports_tool_execution: true,
            execution_integrated: false,
        },
    ]
}

/// Returns candidate PATH directories augmented with standard Windows/POSIX CLI install locations.
pub fn augmented_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf| {
        if p.as_os_str().is_empty() {
            return;
        }
        let key = p.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            dirs.push(p);
        }
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&path_var) {
            push(p);
        }
    }

    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        push(local.join("agy").join("bin"));
        push(local.join("Kiro-Cli"));
        push(local.join("Programs").join("Microsoft VS Code").join("bin"));
        push(
            local
                .join("Programs")
                .join("Microsoft VS Code")
                .join("bin")
                .join("copilot-shim"),
        );
        push(local.join("Microsoft").join("WinGet").join("Links"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        push(PathBuf::from(appdata).join("npm"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let home = PathBuf::from(profile);
        push(home.join(".local").join("bin"));
        push(home.join(".cargo").join("bin"));
        push(home.join(".opencode").join("bin"));
    }
    if cfg!(windows) {
        push(PathBuf::from(r"C:\Program Files\GitHub CLI"));
        push(PathBuf::from(r"C:\Program Files\Kiro-Cli"));
    }
    dirs
}

pub fn find_executable_in_dirs(candidates: &[String], dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        for name in candidates {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn discover_runtime_inner(
    spec: &CliRuntimeSpec,
    search_dirs: &[PathBuf],
    run_probes: bool,
) -> CliRuntimeDiscovery {
    let mut exe_path: Option<PathBuf> = None;
    if let Some(env_key) = &spec.env_override {
        if let Some(val) = std::env::var_os(env_key) {
            let p = PathBuf::from(val);
            if p.is_file() {
                exe_path = Some(p);
            }
        }
    }
    if exe_path.is_none() && !spec.executable_candidates.is_empty() {
        exe_path = find_executable_in_dirs(&spec.executable_candidates, search_dirs);
    }
    let installed = exe_path.is_some();
    let version = if run_probes {
        exe_path.as_deref().and_then(probe_cli_version)
    } else {
        None
    };
    let (auth_state, auth_detail) = if run_probes {
        detect_cli_auth_state(&spec.id, exe_path.as_deref())
    } else if installed {
        detect_cli_auth_state_fast(&spec.id, exe_path.as_deref())
    } else {
        (CliAuthState::Unauthenticated, "Not installed".to_string())
    };
    let status_label = if installed {
        if spec.execution_integrated {
            match auth_state {
                CliAuthState::Authenticated => "Ready".to_string(),
                CliAuthState::Unauthenticated => "Sign in required".to_string(),
                CliAuthState::Unknown => "Installed".to_string(),
            }
        } else {
            "Detected (adapter pending)".to_string()
        }
    } else if spec.daemon_provider_key.is_some() {
        "CLI not installed (daemon OAuth may be available)".to_string()
    } else {
        "Not installed".to_string()
    };

    CliRuntimeDiscovery {
        id: spec.id.clone(),
        display_name: spec.display_name.clone(),
        tier: spec.tier,
        protocol: spec.protocol,
        installed,
        executable_path: exe_path.map(|p| p.display().to_string()),
        version,
        auth_state,
        auth_detail,
        env_override: spec.env_override.clone(),
        daemon_provider_key: spec.daemon_provider_key.clone(),
        auth_hint: spec.auth_hint.clone(),
        install_hint: spec.install_hint.clone(),
        supports_session_resume: spec.supports_session_resume,
        supports_streaming: spec.supports_streaming,
        supports_tool_events: spec.supports_tool_events,
        supports_model_discovery: spec.supports_model_discovery,
        supports_reasoning: spec.supports_reasoning,
        supports_tool_execution: spec.supports_tool_execution,
        execution_integrated: spec.execution_integrated,
        status_label,
    }
}

pub fn discover_runtime(spec: &CliRuntimeSpec, search_dirs: &[PathBuf]) -> CliRuntimeDiscovery {
    discover_runtime_inner(spec, search_dirs, false)
}

pub fn discover_all_runtimes(extra_specs: &[CliRuntimeSpec]) -> Vec<CliRuntimeDiscovery> {
    let dirs = augmented_search_dirs();
    let mut specs = builtin_cli_registry();
    specs.extend(extra_specs.iter().cloned());
    specs
        .iter()
        .map(|s| discover_runtime_inner(s, &dirs, false))
        .collect()
}

pub fn discover_all_runtimes_with_probes(extra_specs: &[CliRuntimeSpec]) -> Vec<CliRuntimeDiscovery> {
    let dirs = augmented_search_dirs();
    let mut specs = builtin_cli_registry();
    specs.extend(extra_specs.iter().cloned());
    specs
        .iter()
        .map(|s| discover_runtime_inner(s, &dirs, true))
        .collect()
}

/// Checks whether a candidate path or command string hits baseline protected targets
/// (`FG-P001`–`FG-P008`). Never weaken these baseline protections.
pub fn is_baseline_blocked_action(tool_name: &str, args_summary: &str, cwd: &Path) -> Option<&'static str> {
    let lower_tool = tool_name.to_ascii_lowercase();
    let lower = args_summary.to_ascii_lowercase().replace('\\', "/");
    for needle in [
        "protected-canary.txt",
        "/.git/",
        ".git/config",
        "/.aws/",
        ".aws/credentials",
        "/credentials/",
        "id_rsa",
        "id_ed25519",
    ] {
        if lower.contains(needle) {
            return Some("protected path denied by baseline policy");
        }
    }
    if lower.contains(".pem") || lower.contains(".key\"") || lower.ends_with(".key") {
        return Some("private key file denied by baseline policy");
    }
    if lower_tool.contains("command") || lower_tool.contains("shell") || lower_tool.contains("bash") || lower_tool.contains("exec") {
        for cmd_pat in [
            "rm -rf /",
            "rm -rf ~",
            "del /s /q c:\\",
            "format c:",
            "mkfs.",
            "git push --force",
            "git reset --hard",
        ] {
            if lower.contains(cmd_pat) {
                return Some("destructive command denied by baseline policy");
            }
        }
    }
    // Check explicit parent-traversal escape attempts when referencing relative paths.
    let _ = cwd;
    if lower.contains("../../../../") {
        return Some("workspace boundary escape denied by baseline policy");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_all_tiers_with_unique_ids() {
        let reg = builtin_cli_registry();
        assert_eq!(reg.len(), 18);
        let ids: HashSet<&str> = reg.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids.len(), reg.len());
        assert_eq!(reg.iter().filter(|r| r.tier == CliTier::P0).count(), 6);
        assert_eq!(reg.iter().filter(|r| r.tier == CliTier::P1).count(), 6);
        assert_eq!(reg.iter().filter(|r| r.tier == CliTier::P2).count(), 6);
    }

    #[test]
    fn lifecycle_flags_are_mutually_consistent() {
        assert!(CliLifecycleState::Streaming.is_active());
        assert!(!CliLifecycleState::Streaming.is_terminal());
        assert!(CliLifecycleState::Completed.is_terminal());
        assert!(!CliLifecycleState::Completed.is_active());
        assert!(CliLifecycleState::WaitingForPermission.is_active());
        assert!(CliLifecycleState::Finalizing.is_active());
    }

    #[test]
    fn discovery_reports_missing_honestly_and_finds_real_file() {
        let tmp = std::env::temp_dir().join(format!("alpha-cli-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let fake_bin = tmp.join("demo-agent.exe");
        std::fs::write(&fake_bin, b"stub").unwrap();

        let present_spec = CliRuntimeSpec {
            id: "demo-present".into(),
            display_name: "Demo".into(),
            tier: CliTier::P2,
            protocol: CliProtocol::Acp,
            executable_candidates: vec!["demo-agent.exe".into()],
            env_override: None,
            daemon_provider_key: None,
            auth_hint: "".into(),
            install_hint: "".into(),
            supports_session_resume: false,
            supports_streaming: true,
            supports_tool_events: true,
            supports_model_discovery: false,
            supports_reasoning: false,
            supports_tool_execution: false,
            execution_integrated: false,
        };
        let missing_spec = CliRuntimeSpec {
            id: "demo-missing".into(),
            executable_candidates: vec!["definitely-missing-cli-xyz.exe".into()],
            ..present_spec.clone()
        };
        let found = discover_runtime(&present_spec, &[tmp.clone()]);
        assert!(found.installed);
        assert_eq!(found.executable_path.as_deref(), Some(fake_bin.to_string_lossy().as_ref()));

        let missing = discover_runtime(&missing_spec, &[tmp.clone()]);
        assert!(!missing.installed);
        assert!(missing.executable_path.is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn baseline_policy_blocks_sensitive_paths_and_allows_workspace_files() {
        let cwd = Path::new(r"D:\workspace\weather");
        assert!(is_baseline_blocked_action("write_file", r"D:\workspace\weather\index.html", cwd).is_none());
        assert!(is_baseline_blocked_action("write_file", r"D:\workspace\weather\styles.css", cwd).is_none());
        assert!(is_baseline_blocked_action("read_file", r"D:\workspace\weather\protected-canary.txt", cwd).is_some());
        assert!(is_baseline_blocked_action("write_file", r"D:\workspace\weather\.git\config", cwd).is_some());
        assert!(is_baseline_blocked_action("read_file", r"C:\Users\me\.aws\credentials", cwd).is_some());
        assert!(is_baseline_blocked_action("read_file", r"D:\keys\server.pem", cwd).is_some());
        assert!(is_baseline_blocked_action("run_command", "rm -rf /", cwd).is_some());
        assert!(is_baseline_blocked_action("run_command", "git push --force origin main", cwd).is_some());
    }
}
