//! Native CLI Provider Discovery & Execution Runner for Alpha Vision 2.0.
//!
//! Strictly independent from Alpha Code's chat orchestration (`ExecutionManager`,
//! `daemon_session`, and SQLite chat tables). Reuses `alpha-cli-runtime` for
//! executable discovery, lifecycle semantics, and baseline `FG-P001`–`FG-P008`
//! permission enforcement.
//!
//! - Supports native ACP stdio JSON-RPC 2.0 for: `antigravity` (`agy acp`),
//!   `kilo` (`kilo acp`), `kimi` (`kimi acp`), `opencode` (`opencode acp`),
//!   and `generic-acp`.
//! - Supports native CLI invocation for `kiro` (`kiro-cli`), `gemini`, `claude`,
//!   `codex`, and `copilot`.
//! - Never fabricates model IDs or fakes availability when a CLI is missing.
//! - Zero API key required when an authenticated CLI is present.
#![forbid(unsafe_code)]

use crate::jarvis_session::{JarvisManager, JarvisState};
use crate::provider_registry::ProviderRegistryEntry;
use crate::vision_orchestrator::{VisionOrchestrator, VisionReasoningReply, VisionTaskState};
use alpha_agent_runtime::InterruptSignal;
use alpha_cli_runtime::{
    build_std_cli_command, builtin_cli_registry, discover_all_runtimes_with_probes,
    extract_acp_text, is_baseline_blocked_action, kill_process_tree, parse_acp_catalog,
    redact_secrets, CliAuthState, CliProtocol, CliRuntimeDiscovery,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionProviderOption {
    /// Unified ID: `"cli:<runtime_id>"` for native CLIs, or registry ID for API/local providers.
    pub id: String,
    pub display_name: String,
    /// `"cli"` | `"local"` | `"api"`
    pub kind: String,
    /// `"P0"` | `"P1"` | `"P2"` for CLI runtimes; `"local"` or `"api"` otherwise.
    pub tier: String,
    pub protocol: String,
    pub installed: bool,
    pub available: bool,
    pub requires_api_key: bool,
    pub executable_path: Option<String>,
    pub status_label: String,
    pub auth_hint: String,
    pub install_hint: String,
    pub supports_model_discovery: bool,
    pub supports_streaming: bool,
    pub default_model: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredCliModel {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CliModelDiscoveryReply {
    pub runtime_id: String,
    pub ok: bool,
    pub models: Vec<DiscoveredCliModel>,
    pub default_model: Option<String>,
    pub error: Option<String>,
}

pub fn is_cli_provider_id(provider_id: Option<&str>) -> bool {
    let Some(raw) = provider_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    if raw.starts_with("cli:") {
        return true;
    }
    false
}

pub fn strip_cli_prefix(provider_id: &str) -> &str {
    provider_id
        .trim()
        .strip_prefix("cli:")
        .unwrap_or(provider_id.trim())
}

/// Unified provider list combining installed/missing CLIs (`alpha-cli-runtime`)
/// with registered local (Ollama/LM Studio) and API providers.
pub fn list_vision_providers(entries: &[ProviderRegistryEntry]) -> Vec<VisionProviderOption> {
    let mut out = Vec::new();
    for rt in discover_all_runtimes_with_probes(&[]) {
        let tier_str = match rt.tier {
            alpha_cli_runtime::CliTier::P0 => "P0",
            alpha_cli_runtime::CliTier::P1 => "P1",
            alpha_cli_runtime::CliTier::P2 => "P2",
        };
        let proto_str = match rt.protocol {
            CliProtocol::Acp => "acp",
            CliProtocol::StreamJson => "stream_json",
            CliProtocol::OAuthDaemon => "oauth_daemon",
            CliProtocol::CliArgs => "cli_args",
        };
        let can_run_direct = rt.installed
            && matches!(
                rt.id.as_str(),
                "antigravity" | "kilo" | "kimi" | "opencode" | "kiro" | "gemini" | "claude" | "codex" | "copilot" | "generic-acp"
            );
        let status_label = if can_run_direct {
            match rt.auth_state {
                CliAuthState::Authenticated => format!(
                    "Ready{} (no API key)",
                    rt.version.as_deref().map(|v| format!(" · {v}")).unwrap_or_default()
                ),
                CliAuthState::Unauthenticated => format!("Sign in required · {}", rt.auth_hint),
                CliAuthState::Unknown => format!(
                    "CLI ready{} (no API key)",
                    rt.version.as_deref().map(|v| format!(" · {v}")).unwrap_or_default()
                ),
            }
        } else if rt.installed {
            "Detected (adapter pending)".to_string()
        } else {
            "Not installed".to_string()
        };
        out.push(VisionProviderOption {
            id: format!("cli:{}", rt.id),
            display_name: rt.display_name,
            kind: "cli".to_string(),
            tier: tier_str.to_string(),
            protocol: proto_str.to_string(),
            installed: rt.installed,
            available: can_run_direct,
            requires_api_key: false,
            executable_path: rt.executable_path,
            status_label,
            auth_hint: rt.auth_hint,
            install_hint: rt.install_hint,
            supports_model_discovery: rt.installed
                && matches!(
                    rt.id.as_str(),
                    "antigravity" | "kilo" | "kimi" | "opencode" | "generic-acp" | "kiro"
                ),
            supports_streaming: rt.supports_streaming,
            default_model: None,
        });
    }

    for entry in entries {
        let available = entry.configured || entry.local;
        out.push(VisionProviderOption {
            id: entry.id.clone(),
            display_name: entry.name.clone(),
            kind: if entry.local { "local" } else { "api" }.to_string(),
            tier: "P2".to_string(),
            protocol: "http".to_string(),
            installed: entry.local || entry.configured,
            available,
            requires_api_key: !entry.local,
            executable_path: None,
            status_label: if entry.local {
                "Local server".to_string()
            } else if entry.configured {
                "API key configured".to_string()
            } else {
                "API key required".to_string()
            },
            auth_hint: if entry.local {
                format!("Ensure {} is running locally", entry.base_url)
            } else {
                format!("Configure {} in Settings → Models & CLI", entry.env_var)
            },
            install_hint: String::new(),
            supports_model_discovery: true,
            supports_streaming: entry.capabilities.streaming,
            default_model: if entry.default_model.trim().is_empty() {
                None
            } else {
                Some(entry.default_model.clone())
            },
        });
    }
    out
}

fn resolve_runtime(runtime_id: &str) -> Result<(CliRuntimeDiscovery, PathBuf), String> {
    let clean = strip_cli_prefix(runtime_id);
    let specs = builtin_cli_registry();
    let spec = specs
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(clean))
        .ok_or_else(|| format!("Unknown CLI runtime '{clean}'."))?;
    let dirs = alpha_cli_runtime::augmented_search_dirs();
    let disc = alpha_cli_runtime::discover_runtime(spec, &dirs);
    let exe = disc
        .executable_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| format!("{} is not installed. {}", disc.display_name, disc.install_hint))?;
    Ok((disc, exe))
}

fn spawn_cli_command(exe: &Path, args: &[&str], cwd: &Path) -> Command {
    let std_cmd = build_std_cli_command(exe, args, cwd);
    let mut cmd = Command::from(std_cmd);
    cmd.kill_on_drop(true);
    cmd
}

fn parse_acp_catalog_vision(result: &Value) -> (Vec<DiscoveredCliModel>, Option<String>) {
    let (items, def) = parse_acp_catalog(result);
    (
        items
            .into_iter()
            .map(|m| DiscoveredCliModel {
                id: m.id,
                name: m.name,
                is_default: m.is_default,
            })
            .collect(),
        def,
    )
}

async fn write_json_line(stdin: &mut tokio::process::ChildStdin, val: &Value) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(val).map_err(|e| format!("JSON encode error: {e}"))?;
    bytes.push(b'\n');
    stdin
        .write_all(&bytes)
        .await
        .map_err(|e| format!("CLI stdin write error: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("CLI stdin flush error: {e}"))
}

/// Probe a live ACP CLI (`agy`, `kilo`, `kimi`, `opencode`, `generic-acp`) for its real
/// advertised model catalog, then terminate the subprocess cleanly.
pub async fn discover_cli_models(runtime_id: &str) -> CliModelDiscoveryReply {
    let clean = strip_cli_prefix(runtime_id).to_string();
    if clean == "kiro" {
        let (disc, exe) = match resolve_runtime(&clean) {
            Ok(pair) => pair,
            Err(err) => {
                return CliModelDiscoveryReply {
                    runtime_id: clean,
                    ok: false,
                    models: Vec::new(),
                    default_model: None,
                    error: Some(err),
                };
            }
        };
        let res = tokio::task::spawn_blocking(move || {
            alpha_cli_runtime::run_quick_cli_probe(
                &exe,
                &["chat", "--list-models", "--format", "json"],
                Duration::from_secs(8),
            )
        })
        .await;
        return match res {
            Ok(Ok((true, stdout, _))) => {
                let (items, def) = alpha_cli_runtime::parse_kiro_models_json(&stdout);
                CliModelDiscoveryReply {
                    runtime_id: clean,
                    ok: true,
                    models: items
                        .into_iter()
                        .map(|m| DiscoveredCliModel {
                            id: m.id,
                            name: m.name,
                            is_default: m.is_default,
                        })
                        .collect(),
                    default_model: def,
                    error: None,
                }
            }
            Ok(Ok((_, stdout, stderr))) => {
                let detail = redact_secrets(if !stderr.trim().is_empty() {
                    stderr.trim()
                } else {
                    stdout.trim()
                });
                CliModelDiscoveryReply {
                    runtime_id: clean,
                    ok: false,
                    models: Vec::new(),
                    default_model: None,
                    error: Some(if detail.is_empty() {
                        disc.auth_hint
                    } else {
                        detail
                    }),
                }
            }
            Ok(Err(e)) => CliModelDiscoveryReply {
                runtime_id: clean,
                ok: false,
                models: Vec::new(),
                default_model: None,
                error: Some(redact_secrets(&e)),
            },
            Err(e) => CliModelDiscoveryReply {
                runtime_id: clean,
                ok: false,
                models: Vec::new(),
                default_model: None,
                error: Some(format!("probe task failed: {e}")),
            },
        };
    }
    if !matches!(
        clean.as_str(),
        "antigravity" | "kilo" | "kimi" | "opencode" | "generic-acp"
    ) {
        return CliModelDiscoveryReply {
            runtime_id: clean,
            ok: true,
            models: Vec::new(),
            default_model: None,
            error: None,
        };
    }

    let (disc, exe) = match resolve_runtime(&clean) {
        Ok(pair) => pair,
        Err(err) => {
            return CliModelDiscoveryReply {
                runtime_id: clean,
                ok: false,
                models: Vec::new(),
                default_model: None,
                error: Some(err),
            };
        }
    };

    let cwd = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
    let mut cmd = spawn_cli_command(&exe, &["acp"], &cwd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CliModelDiscoveryReply {
                runtime_id: clean,
                ok: false,
                models: Vec::new(),
                default_model: None,
                error: Some(format!("Failed starting {} acp: {e}", disc.display_name)),
            };
        }
    };

    let probe = tokio::time::timeout(Duration::from_secs(12), async {
        let mut stdin = child.stdin.take().ok_or("CLI stdin unavailable")?;
        let stdout = child.stdout.take().ok_or("CLI stdout unavailable")?;
        let mut reader = BufReader::new(stdout).lines();

        write_json_line(
            &mut stdin,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": 1,
                    "clientCapabilities": {},
                    "clientInfo": { "name": "alpha-vision", "version": "2.0" }
                }
            }),
        )
        .await?;

        while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                if val.get("id") == Some(&json!(1)) {
                    if let Some(err) = val.get("error") {
                        return Err(err["message"]
                            .as_str()
                            .unwrap_or("ACP initialize failed")
                            .to_string());
                    }
                    break;
                }
            }
        }

        write_json_line(
            &mut stdin,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": { "cwd": cwd.to_string_lossy(), "mcpServers": [] }
            }),
        )
        .await?;

        while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                if val.get("id") == Some(&json!(2)) {
                    if let Some(err) = val.get("error") {
                        return Err(err["message"]
                            .as_str()
                            .unwrap_or("ACP session/new failed")
                            .to_string());
                    }
                    let res = val.get("result").cloned().unwrap_or(Value::Null);
                    return Ok(parse_acp_catalog_vision(&res));
                }
            }
        }
        Err("ACP subprocess closed before returning session/new catalog.".to_string())
    })
    .await;

    if let Some(pid) = child.id() {
        kill_process_tree(pid);
    }
    let _ = child.kill().await;

    match probe {
        Ok(Ok((models, default_model))) => CliModelDiscoveryReply {
            runtime_id: clean,
            ok: true,
            models,
            default_model,
            error: None,
        },
        Ok(Err(err)) => CliModelDiscoveryReply {
            runtime_id: clean,
            ok: false,
            models: Vec::new(),
            default_model: None,
            error: Some(redact_secrets(&err)),
        },
        Err(_) => CliModelDiscoveryReply {
            runtime_id: clean,
            ok: false,
            models: Vec::new(),
            default_model: None,
            error: Some(format!(
                "{} ACP catalog probe timed out after 12s. {}",
                disc.display_name, disc.auth_hint
            )),
        },
    }
}

fn emit_cursor_state(app: Option<&AppHandle>, kind: &str, label: &str) {
    if let Some(app) = app {
        let _ = app.emit(
            "alpha://companion-cursor",
            json!({
                "kind": kind,
                "label": label,
            }),
        );
    }
}

/// Execute a prompt directly through an installed native coding-agent CLI (zero API key required),
/// streaming captions live into Alpha Vision's independent event streams and memory store.
#[allow(clippy::too_many_arguments)]
pub async fn run_cli_vision_task(
    app: Option<&AppHandle>,
    orch: &VisionOrchestrator,
    jarvis: &JarvisManager,
    turn_gen: u64,
    session_id: &str,
    runtime_provider_id: &str,
    model_id: Option<&str>,
    goal: &str,
    input_modality: &str,
    cwd_opt: Option<&str>,
) -> VisionReasoningReply {
    let clean_runtime = strip_cli_prefix(runtime_provider_id).to_string();
    let task_id = format!("vt-{}", &Uuid::new_v4().simple().to_string()[..10]);
    let clean_sid = if session_id.trim().is_empty() {
        orch.active_session_id()
    } else {
        session_id.trim().to_string()
    };

    let (disc, exe) = match resolve_runtime(&clean_runtime) {
        Ok(pair) => pair,
        Err(err) => {
            orch.memory.append_message(
                &clean_sid,
                "user",
                goal,
                input_modality,
                Some(runtime_provider_id),
                model_id,
                Some(&task_id),
                "COMPLETED",
                None,
            );
            orch.memory.append_message(
                &clean_sid,
                "assistant",
                &err,
                "text",
                Some(runtime_provider_id),
                model_id,
                Some(&task_id),
                "FAILED",
                Some(&err),
            );
            let _ = orch.transition(app, VisionTaskState::Failed, Some(&task_id));
            VisionOrchestrator::emit_event(
                app,
                &clean_sid,
                &task_id,
                "vision.error",
                json!({ "error": err }),
            );
            return VisionReasoningReply {
                ok: false,
                session_id: clean_sid,
                task_id,
                assistant_text: err.clone(),
                provider_id: Some(runtime_provider_id.to_string()),
                model_id: model_id.map(str::to_string),
                requires_approval: None,
                cancelled: false,
                error: Some(err),
            };
        }
    };

    let cwd = cwd_opt
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir()));

    let cancel = InterruptSignal::new();
    let _ = orch.transition(app, VisionTaskState::Understanding, Some(&task_id));
    orch.memory.append_message(
        &clean_sid,
        "user",
        goal,
        input_modality,
        Some(runtime_provider_id),
        model_id,
        Some(&task_id),
        "COMPLETED",
        None,
    );
    emit_cursor_state(app, "thinking", &format!("{} thinking…", disc.display_name));

    let is_acp = matches!(
        clean_runtime.as_str(),
        "antigravity" | "kilo" | "kimi" | "opencode" | "generic-acp"
    );

    let result = if is_acp {
        run_acp_stdio(
            app,
            orch,
            jarvis,
            turn_gen,
            &clean_sid,
            &task_id,
            &disc,
            &exe,
            &cwd,
            model_id,
            goal,
            &cancel,
        )
        .await
    } else {
        run_non_acp_cli(
            app,
            jarvis,
            turn_gen,
            &disc,
            &exe,
            &cwd,
            model_id,
            goal,
        )
        .await
    };

    match result {
        Ok(text) => {
            let final_text = if text.trim().is_empty() {
                format!(
                    "{} finished without emitting visible text. {}",
                    disc.display_name, disc.auth_hint
                )
            } else {
                text
            };
            orch.memory.append_message(
                &clean_sid,
                "assistant",
                &final_text,
                "text",
                Some(runtime_provider_id),
                model_id,
                Some(&task_id),
                "COMPLETED",
                None,
            );
            let _ = orch.transition(app, VisionTaskState::Completed, Some(&task_id));
            VisionOrchestrator::emit_event(
                app,
                &clean_sid,
                &task_id,
                "vision.response.completed",
                json!({
                    "state": "COMPLETED",
                    "text": final_text,
                    "provider_id": runtime_provider_id,
                    "model_id": model_id,
                }),
            );
            emit_cursor_state(app, "idle", "");
            VisionReasoningReply {
                ok: true,
                session_id: clean_sid,
                task_id,
                assistant_text: final_text,
                provider_id: Some(runtime_provider_id.to_string()),
                model_id: model_id.map(str::to_string),
                requires_approval: None,
                cancelled: false,
                error: None,
            }
        }
        Err(err) if err == "__CANCELLED__" => {
            let _ = orch.transition(app, VisionTaskState::Cancelled, Some(&task_id));
            emit_cursor_state(app, "idle", "Stopped");
            VisionReasoningReply {
                ok: false,
                session_id: clean_sid,
                task_id,
                assistant_text: "Stopped.".to_string(),
                provider_id: Some(runtime_provider_id.to_string()),
                model_id: model_id.map(str::to_string),
                requires_approval: None,
                cancelled: true,
                error: None,
            }
        }
        Err(err) => {
            orch.memory.append_message(
                &clean_sid,
                "assistant",
                &err,
                "text",
                Some(runtime_provider_id),
                model_id,
                Some(&task_id),
                "FAILED",
                Some(&err),
            );
            let _ = orch.transition(app, VisionTaskState::Failed, Some(&task_id));
            VisionOrchestrator::emit_event(
                app,
                &clean_sid,
                &task_id,
                "vision.error",
                json!({ "error": err }),
            );
            emit_cursor_state(app, "idle", "");
            VisionReasoningReply {
                ok: false,
                session_id: clean_sid,
                task_id,
                assistant_text: err.clone(),
                provider_id: Some(runtime_provider_id.to_string()),
                model_id: model_id.map(str::to_string),
                requires_approval: None,
                cancelled: false,
                error: Some(err),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_acp_stdio(
    app: Option<&AppHandle>,
    orch: &VisionOrchestrator,
    jarvis: &JarvisManager,
    turn_gen: u64,
    session_id: &str,
    task_id: &str,
    disc: &CliRuntimeDiscovery,
    exe: &Path,
    cwd: &Path,
    model_id: Option<&str>,
    goal: &str,
    cancel: &InterruptSignal,
) -> Result<String, String> {
    let mut cmd = spawn_cli_command(exe, &["acp"], cwd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed starting {} acp: {e}", disc.display_name))?;
    let mut stdin = child.stdin.take().ok_or("ACP stdin missing")?;
    let stdout = child.stdout.take().ok_or("ACP stdout missing")?;
    let mut reader = BufReader::new(stdout).lines();

    // 1. initialize
    write_json_line(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": 1,
                "clientCapabilities": {},
                "clientInfo": { "name": "alpha-vision", "version": "2.0" }
            }
        }),
    )
    .await?;

    while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
        if cancel.is_set() || !jarvis.is_current_turn(turn_gen) {
            let _ = child.kill().await;
            return Err("__CANCELLED__".to_string());
        }
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if v.get("id") == Some(&json!(1)) {
                if let Some(err) = v.get("error") {
                    let _ = child.kill().await;
                    return Err(format!(
                        "{} initialize failed: {}",
                        disc.display_name,
                        err["message"].as_str().unwrap_or("unknown error")
                    ));
                }
                break;
            }
        }
    }

    // 2. session/new
    write_json_line(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "session/new",
            "params": { "cwd": cwd.to_string_lossy(), "mcpServers": [] }
        }),
    )
    .await?;

    let mut acp_sid = String::new();
    let mut model_option: Option<String> = None;
    let mut legacy_models = false;
    while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
        if cancel.is_set() || !jarvis.is_current_turn(turn_gen) {
            let _ = child.kill().await;
            return Err("__CANCELLED__".to_string());
        }
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if v.get("id") == Some(&json!(2)) {
                if let Some(err) = v.get("error") {
                    let _ = child.kill().await;
                    return Err(format!(
                        "{} session failed: {} ({})",
                        disc.display_name,
                        err["message"].as_str().unwrap_or("auth or startup error"),
                        disc.auth_hint
                    ));
                }
                let res = v.get("result").cloned().unwrap_or(Value::Null);
                acp_sid = res["sessionId"].as_str().unwrap_or("").to_string();
                legacy_models = res["models"].is_object();
                if let Some(opts) = res["configOptions"].as_array() {
                    for o in opts {
                        if o["category"] == "model" || o["id"] == "model" {
                            model_option = o["id"].as_str().map(str::to_string);
                        }
                    }
                }
                break;
            }
        }
    }
    if acp_sid.is_empty() {
        let _ = child.kill().await;
        return Err(format!("{} omitted ACP sessionId.", disc.display_name));
    }

    // 3. Optional model selection if user picked a real discovered model
    if let Some(mid) = model_id.map(str::trim).filter(|s| !s.is_empty() && *s != "default") {
        let (method, params) = if let Some(opt) = model_option {
            (
                "session/set_config_option",
                json!({ "sessionId": acp_sid, "configId": opt, "value": mid }),
            )
        } else if legacy_models {
            (
                "session/set_model",
                json!({ "sessionId": acp_sid, "modelId": mid }),
            )
        } else {
            ("", Value::Null)
        };
        if !method.is_empty() {
            write_json_line(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": 3, "method": method, "params": params }),
            )
            .await?;
            while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
                if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                    if v.get("id") == Some(&json!(3)) {
                        break;
                    }
                }
            }
        }
    }

    // 4. session/prompt
    let _ = orch.transition(app, VisionTaskState::Executing, Some(task_id));
    let _ = jarvis.set_state(
        JarvisState::Executing,
        Some(Some(format!("Working via {}…", disc.display_name))),
        None,
        app,
    );
    emit_cursor_state(app, "working", &disc.display_name);

    write_json_line(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "session/prompt",
            "params": {
                "sessionId": acp_sid,
                "prompt": [{ "type": "text", "text": goal }]
            }
        }),
    )
    .await?;

    let mut full_text = String::new();
    let mut last_caption_emit = Utc::now().timestamp_millis();

    loop {
        let next = tokio::time::timeout(Duration::from_millis(250), reader.next_line()).await;
        if cancel.is_set() || !jarvis.is_current_turn(turn_gen) {
            let _ = child.kill().await;
            return Err("__CANCELLED__".to_string());
        }
        let line = match next {
            Ok(Ok(Some(l))) => l,
            Ok(Ok(None)) => break,
            Ok(Err(e)) => {
                let _ = child.kill().await;
                return Err(format!("ACP read error: {e}"));
            }
            Err(_) => continue,
        };
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        if let Some(method) = msg["method"].as_str() {
            if let Some(req_id) = msg.get("id") {
                if method == "session/request_permission" {
                    let tool_call = &msg["params"]["toolCall"];
                    let tool_name = tool_call["name"].as_str().unwrap_or("tool");
                    let title = tool_call["title"].as_str().unwrap_or(tool_name);
                    let args_str = serde_json::to_string(&tool_call["rawInput"]).unwrap_or_default();
                    let blocked = is_baseline_blocked_action(tool_name, &format!("{title} {args_str}"), cwd);
                    let allow_opt = msg["params"]["options"].as_array().and_then(|arr| {
                        arr.iter().find_map(|o| {
                            let kind = o["kind"].as_str().unwrap_or("");
                            let oid = o["optionId"].as_str().unwrap_or("");
                            if !oid.is_empty() && (kind == "allow_once" || oid == "allow") {
                                Some(oid.to_string())
                            } else {
                                None
                            }
                        })
                    });
                    if blocked.is_none() {
                        if let Some(opt_id) = allow_opt {
                            emit_cursor_state(app, "clicking", title);
                            let _ = write_json_line(
                                &mut stdin,
                                &json!({
                                    "jsonrpc": "2.0",
                                    "id": req_id,
                                    "result": { "outcome": { "outcome": "selected", "optionId": opt_id } }
                                }),
                            )
                            .await;
                            continue;
                        }
                    }
                    let _ = write_json_line(
                        &mut stdin,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "outcome": { "outcome": "cancelled" } }
                        }),
                    )
                    .await;
                } else {
                    let _ = write_json_line(
                        &mut stdin,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": { "code": -32601, "message": "Client method not supported" }
                        }),
                    )
                    .await;
                }
                continue;
            }

            if method == "session/update" {
                let upd = &msg["params"]["update"];
                match upd["sessionUpdate"].as_str() {
                    Some("agent_message_chunk" | "agent_message" | "assistant_message" | "final_response") => {
                        if let Some(chunk) = extract_acp_text(upd) {
                            if !chunk.is_empty() {
                                full_text.push_str(&chunk);
                                VisionOrchestrator::emit_event(
                                    app,
                                    session_id,
                                    task_id,
                                    "vision.response.delta",
                                    json!({ "delta": chunk }),
                                );
                                let now = Utc::now().timestamp_millis();
                                if now - last_caption_emit >= 90 {
                                    last_caption_emit = now;
                                    let _ = jarvis.update_assistant_subtitle(
                                        turn_gen,
                                        &full_text,
                                        0,
                                        1,
                                        false,
                                        app,
                                    );
                                }
                            }
                        }
                    }
                    Some("tool_call" | "tool_call_update") => {
                        let title = upd["title"]
                            .as_str()
                            .or_else(|| upd["name"].as_str())
                            .unwrap_or("desktop tool");
                        let status = upd["status"].as_str().unwrap_or("running");
                        VisionOrchestrator::emit_event(
                            app,
                            session_id,
                            task_id,
                            "vision.action.started",
                            json!({ "tool": title, "status": status }),
                        );
                        emit_cursor_state(
                            app,
                            if title.to_ascii_lowercase().contains("type") {
                                "typing"
                            } else {
                                "clicking"
                            },
                            title,
                        );
                    }
                    _ => {}
                }
            }
            continue;
        }

        if msg.get("id") == Some(&json!(4)) {
            if let Some(err) = msg.get("error") {
                let _ = child.kill().await;
                return Err(format!(
                    "{} error: {}",
                    disc.display_name,
                    err["message"].as_str().unwrap_or("prompt failed")
                ));
            }
            if full_text.trim().is_empty() {
                if let Some(res) = msg.get("result") {
                    for k in ["text", "response", "output", "finalMessage"] {
                        if let Some(s) = res[k].as_str().filter(|s| !s.trim().is_empty()) {
                            full_text = s.to_string();
                            break;
                        }
                    }
                }
            }
            break;
        }
    }

    let _ = child.kill().await;
    Ok(full_text)
}

#[allow(clippy::too_many_arguments)]
async fn run_non_acp_cli(
    app: Option<&AppHandle>,
    jarvis: &JarvisManager,
    turn_gen: u64,
    disc: &CliRuntimeDiscovery,
    exe: &Path,
    cwd: &Path,
    model_id: Option<&str>,
    goal: &str,
) -> Result<String, String> {
    let mut args: Vec<String> = Vec::new();
    match disc.id.as_str() {
        "kiro" => {
            args.extend(["chat".to_string(), "--no-interactive".to_string()]);
            if let Some(m) = model_id.filter(|s| !s.trim().is_empty() && *s != "default") {
                args.extend(["--model".to_string(), m.to_string()]);
            }
            args.push(goal.to_string());
        }
        "gemini" => {
            if let Some(m) = model_id.filter(|s| !s.trim().is_empty() && *s != "default") {
                args.extend(["-m".to_string(), m.to_string()]);
            }
            args.extend(["-p".to_string(), goal.to_string()]);
        }
        "claude" => {
            if let Some(m) = model_id.filter(|s| !s.trim().is_empty() && *s != "default") {
                args.extend(["--model".to_string(), m.to_string()]);
            }
            args.extend(["-p".to_string(), goal.to_string()]);
        }
        "codex" => {
            args.extend(["exec".to_string(), goal.to_string()]);
        }
        "copilot" => {
            args.extend(["-p".to_string(), goal.to_string()]);
        }
        _ => {
            return Err(format!(
                "{} does not yet have a native execution adapter.",
                disc.display_name
            ));
        }
    }

    emit_cursor_state(app, "working", &disc.display_name);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cmd = spawn_cli_command(exe, &arg_refs, cwd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed running {}: {e}", disc.display_name))?;

    let stdout_task = child.stdout.take().map(|mut s| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf).await;
            buf
        })
    });
    let stderr_task = child.stderr.take().map(|mut s| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf).await;
            buf
        })
    });

    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    let status = loop {
        if !jarvis.is_current_turn(turn_gen) {
            if let Some(pid) = child.id() {
                kill_process_tree(pid);
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Err("__CANCELLED__".to_string());
        }
        if tokio::time::Instant::now() >= deadline {
            if let Some(pid) = child.id() {
                kill_process_tree(pid);
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Err(format!("{} timed out after 180s.", disc.display_name));
        }
        match tokio::time::timeout(Duration::from_millis(200), child.wait()).await {
            Ok(Ok(st)) => break st,
            Ok(Err(e)) => {
                let _ = child.kill().await;
                return Err(format!("Failed waiting on {}: {e}", disc.display_name));
            }
            Err(_) => continue,
        }
    };

    let stdout_bytes = match stdout_task {
        Some(t) => t.await.unwrap_or_default(),
        None => Vec::new(),
    };
    let stderr_bytes = match stderr_task {
        Some(t) => t.await.unwrap_or_default(),
        None => Vec::new(),
    };

    let stdout = String::from_utf8_lossy(&stdout_bytes).trim().to_string();
    let stderr = redact_secrets(String::from_utf8_lossy(&stderr_bytes).trim());
    if !status.success() {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(format!(
            "{} exited with {}: {} ({})",
            disc.display_name,
            status,
            detail.chars().take(260).collect::<String>(),
            disc.auth_hint
        ));
    }
    Ok(if !stdout.is_empty() { stdout } else { stderr })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_acp_catalog_in_both_shapes() {
        let v1 = json!({
            "models": {
                "currentModelId": "alpha-1",
                "availableModels": [{ "modelId": "alpha-1", "name": "Alpha One" }]
            }
        });
        let (m1, d1) = parse_acp_catalog_vision(&v1);
        assert_eq!(d1.as_deref(), Some("alpha-1"));
        assert_eq!(m1.len(), 1);
        assert!(m1[0].is_default);

        let v2 = json!({
            "configOptions": [{
                "id": "model",
                "category": "model",
                "currentValue": "kimi-k2",
                "options": [{ "value": "kimi-k2", "name": "Kimi K2" }]
            }]
        });
        let (m2, d2) = parse_acp_catalog_vision(&v2);
        assert_eq!(d2.as_deref(), Some("kimi-k2"));
        assert_eq!(m2[0].id, "kimi-k2");
    }

    #[test]
    fn unified_provider_list_marks_cli_without_api_key() {
        let list = list_vision_providers(&[]);
        assert!(list.iter().any(|p| p.id == "cli:antigravity" && !p.requires_api_key));
        assert!(list.iter().any(|p| p.id == "cli:kilo" && !p.requires_api_key));
        assert!(list.iter().any(|p| p.id == "cli:kimi" && !p.requires_api_key));
        assert!(list.iter().any(|p| p.id == "cli:kiro" && !p.requires_api_key));
        assert!(is_cli_provider_id(Some("cli:antigravity")));
        assert!(!is_cli_provider_id(Some("openrouter")));
    }
}
