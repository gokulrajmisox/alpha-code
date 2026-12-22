//! Native Kiro CLI (`kiro-cli chat`) provider adapter.
//!
//! Uses Kiro's verified native CLI interface (`kiro-cli 3.13.0`):
//! - Model discovery: `kiro-cli chat --list-models --format json`
//! - Non-interactive streaming execution: `kiro-cli chat --no-interactive [--model <m>] [--resume-id <id>] <prompt>`
//! - Never fabricates model IDs or auth states.
//!
//! Strictly `#![deny(unsafe_code)]`.

use alpha_cli_runtime::{
    CliAuthState, CliModelDescriptor, augmented_search_dirs, build_std_cli_command,
    builtin_cli_registry, discover_runtime, kill_process_tree, parse_kiro_models_json,
    redact_secrets, run_quick_cli_probe,
};
use alpha_message_types::{ContentBlock, Message, Role, StreamEvent, ToolDefinition};
use alpha_provider_core::{EventStream, ModelRoute, Provider};
use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

const KIRO_RUNTIME_ID: &str = "kiro";
const KIRO_DISPLAY_NAME: &str = "Kiro CLI";
const KIRO_API_METHOD: &str = "kiro-cli";
const KIRO_AUTH_HINT: &str = "Run `kiro-cli login` or set KIRO_API_KEY";

#[derive(Clone, Debug, Default)]
struct KiroCatalogCache {
    models: Vec<CliModelDescriptor>,
    last_error: Option<String>,
}

#[derive(Clone)]
pub struct KiroCliProvider {
    model: Arc<RwLock<String>>,
    catalog: Arc<RwLock<KiroCatalogCache>>,
    binding: Arc<RwLock<(String, PathBuf)>>,
    #[cfg(test)]
    test_exe: Option<PathBuf>,
}

impl Default for KiroCliProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl KiroCliProvider {
    pub fn new() -> Self {
        Self {
            model: Arc::new(RwLock::new("default".to_string())),
            catalog: Arc::new(RwLock::new(KiroCatalogCache::default())),
            binding: Arc::new(RwLock::new((
                String::new(),
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            ))),
            #[cfg(test)]
            test_exe: None,
        }
    }

    fn resolve_exe(&self) -> Result<PathBuf> {
        #[cfg(test)]
        if let Some(ref p) = self.test_exe {
            return Ok(p.clone());
        }
        let specs = builtin_cli_registry();
        let spec = specs
            .iter()
            .find(|s| s.id == KIRO_RUNTIME_ID)
            .context("Kiro runtime spec missing")?;
        discover_runtime(spec, &augmented_search_dirs())
            .executable_path
            .map(PathBuf::from)
            .with_context(|| format!("Kiro CLI is not installed. {}", spec.install_hint))
    }

    fn current_binding(&self) -> (String, PathBuf) {
        self.binding
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

#[async_trait]
impl Provider for KiroCliProvider {
    fn set_session_id(&self, session_id: &str) {
        self.binding
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .0 = session_id.to_string();
    }

    fn set_working_dir(&self, dir: &Path) {
        self.binding
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .1 = dir.to_path_buf();
    }

    fn owns_agent_loop(&self) -> bool {
        true
    }

    fn handles_tools_internally(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        KIRO_RUNTIME_ID
    }

    fn display_name(&self) -> String {
        KIRO_DISPLAY_NAME.to_string()
    }

    fn model(&self) -> String {
        self.model.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_model(&self, model: &str) -> Result<()> {
        let cleaned = model
            .trim()
            .strip_prefix("kiro:")
            .unwrap_or(model.trim())
            .to_string();
        ensure!(!cleaned.is_empty(), "Kiro model cannot be empty");
        *self.model.write().unwrap_or_else(|e| e.into_inner()) = cleaned;
        Ok(())
    }

    fn available_models_display(&self) -> Vec<String> {
        self.catalog
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .models
            .iter()
            .map(|m| m.id.clone())
            .collect()
    }

    fn model_routes(&self) -> Vec<ModelRoute> {
        let cache = self.catalog.read().unwrap_or_else(|e| e.into_inner()).clone();
        let specs = builtin_cli_registry();
        let disc = specs
            .iter()
            .find(|s| s.id == KIRO_RUNTIME_ID)
            .map(|s| discover_runtime(s, &augmented_search_dirs()));
        let installed = disc.as_ref().is_some_and(|d| d.installed);
        let auth_state = disc
            .as_ref()
            .map(|d| d.auth_state)
            .unwrap_or(CliAuthState::Unknown);

        if !cache.models.is_empty() {
            return cache
                .models
                .iter()
                .map(|m| ModelRoute {
                    model: format!("kiro:{}", m.id),
                    provider: KIRO_DISPLAY_NAME.to_string(),
                    api_method: KIRO_API_METHOD.to_string(),
                    available: installed && auth_state != CliAuthState::Unauthenticated,
                    detail: if m.is_default {
                        "Kiro CLI · default".to_string()
                    } else {
                        "Kiro CLI".to_string()
                    },
                    usage: None,
                    cheapness: None,
                })
                .collect();
        }

        let (available, detail) = if !installed {
            (false, "Not installed".to_string())
        } else if let Some(err) = cache.last_error {
            (false, err)
        } else if auth_state == CliAuthState::Unauthenticated {
            (false, KIRO_AUTH_HINT.to_string())
        } else {
            (true, "Kiro CLI ready".to_string())
        };
        vec![ModelRoute {
            model: "kiro:default".to_string(),
            provider: KIRO_DISPLAY_NAME.to_string(),
            api_method: KIRO_API_METHOD.to_string(),
            available,
            detail,
            usage: None,
            cheapness: None,
        }]
    }

    async fn prefetch_models(&self) -> Result<()> {
        let exe = self.resolve_exe()?;
        let res = tokio::task::spawn_blocking(move || {
            run_quick_cli_probe(
                &exe,
                &["chat", "--list-models", "--format", "json"],
                Duration::from_secs(8),
            )
        })
        .await
        .context("kiro model probe task failed")?;

        match res {
            Ok((true, stdout, _)) => {
                let (models, _) = parse_kiro_models_json(&stdout);
                *self.catalog.write().unwrap_or_else(|e| e.into_inner()) = KiroCatalogCache {
                    models,
                    last_error: None,
                };
                alpha_base::bus::Bus::global().publish_models_updated();
                Ok(())
            }
            Ok((_, stdout, stderr)) => {
                let detail = redact_secrets(if !stderr.trim().is_empty() {
                    stderr.trim()
                } else {
                    stdout.trim()
                });
                let msg = if detail.is_empty() {
                    KIRO_AUTH_HINT.to_string()
                } else {
                    detail
                };
                *self.catalog.write().unwrap_or_else(|e| e.into_inner()) = KiroCatalogCache {
                    models: Vec::new(),
                    last_error: Some(msg.clone()),
                };
                Err(anyhow::anyhow!("{msg}"))
            }
            Err(e) => {
                let msg = redact_secrets(&e);
                *self.catalog.write().unwrap_or_else(|e| e.into_inner()) = KiroCatalogCache {
                    models: Vec::new(),
                    last_error: Some(msg.clone()),
                };
                Err(anyhow::anyhow!("{msg}"))
            }
        }
    }

    async fn complete(
        &self,
        messages: &[Message],
        _tools: &[ToolDefinition],
        _system: &str,
        resume_session_id: Option<&str>,
    ) -> Result<EventStream> {
        let exe = self.resolve_exe()?;
        let (_, cwd) = self.current_binding();
        let selected_model = self.model();
        let resume = resume_session_id.map(str::to_string);
        let prompt = messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User)
            .map(|m| {
                m.content
                    .iter()
                    .filter_map(|b| match b {
                        ContentBlock::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|s| !s.trim().is_empty())
            .context("Kiro CLI requires a non-empty user message")?;

        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            let mut args = vec!["chat".to_string(), "--no-interactive".to_string()];
            if selected_model != "default" && !selected_model.trim().is_empty() {
                args.push("--model".to_string());
                args.push(selected_model);
            }
            if let Some(sid) = resume.filter(|s| !s.trim().is_empty()) {
                args.push("--resume-id".to_string());
                args.push(sid);
            }
            args.push(prompt);

            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let std_cmd = build_std_cli_command(&exe, &arg_refs, &cwd);
            let mut cmd = tokio::process::Command::from(std_cmd);
            cmd.stdin(std::process::Stdio::null());
            cmd.kill_on_drop(true);

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx
                        .send(Ok(StreamEvent::Error {
                            message: redact_secrets(&format!("Failed starting Kiro CLI: {e}")),
                            retry_after_secs: None,
                        }))
                        .await;
                    return;
                }
            };
            let pid = child.id();
            let mut stdout = match child.stdout.take() {
                Some(s) => s,
                None => {
                    if let Some(p) = pid {
                        kill_process_tree(p);
                    }
                    let _ = tx
                        .send(Ok(StreamEvent::Error {
                            message: "Kiro CLI stdout unavailable".to_string(),
                            retry_after_secs: None,
                        }))
                        .await;
                    return;
                }
            };
            let stderr_task = child.stderr.take().map(|mut s| {
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let _ = s.read_to_end(&mut buf).await;
                    String::from_utf8_lossy(&buf).to_string()
                })
            });

            let mut buf = [0u8; 4096];
            let mut emitted_any = false;
            loop {
                if tx.is_closed() {
                    if let Some(p) = pid {
                        kill_process_tree(p);
                    }
                    let _ = child.kill().await;
                    return;
                }
                match tokio::time::timeout(Duration::from_millis(250), stdout.read(&mut buf)).await {
                    Ok(Ok(0)) => break,
                    Ok(Ok(n)) => {
                        let chunk = String::from_utf8_lossy(&buf[..n]).to_string();
                        if !chunk.is_empty() {
                            emitted_any = true;
                            if tx.send(Ok(StreamEvent::TextDelta(chunk))).await.is_err() {
                                if let Some(p) = pid {
                                    kill_process_tree(p);
                                }
                                let _ = child.kill().await;
                                return;
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        let _ = tx
                            .send(Ok(StreamEvent::Error {
                                message: redact_secrets(&format!("Kiro read error: {e}")),
                                retry_after_secs: None,
                            }))
                            .await;
                        return;
                    }
                    Err(_) => continue,
                }
            }

            let status = child.wait().await;
            let stderr = match stderr_task {
                Some(t) => t.await.unwrap_or_default(),
                None => String::new(),
            };

            match status {
                Ok(st) if st.success() => {
                    let _ = tx
                        .send(Ok(StreamEvent::MessageEnd {
                            stop_reason: Some("end_turn".to_string()),
                        }))
                        .await;
                }
                Ok(st) => {
                    let detail = redact_secrets(stderr.trim());
                    let msg = if !detail.is_empty() {
                        format!("Kiro CLI exited ({st}): {detail}")
                    } else {
                        format!("Kiro CLI exited ({st}). {KIRO_AUTH_HINT}")
                    };
                    let _ = tx
                        .send(Ok(StreamEvent::Error {
                            message: msg,
                            retry_after_secs: None,
                        }))
                        .await;
                }
                Err(e) if !emitted_any => {
                    let _ = tx
                        .send(Ok(StreamEvent::Error {
                            message: redact_secrets(&format!("Kiro CLI wait error: {e}")),
                            retry_after_secs: None,
                        }))
                        .await;
                }
                Err(_) => {}
            }
        });

        Ok(Box::pin(ReceiverStream::new(rx)))
    }

    fn fork(&self) -> Arc<dyn Provider> {
        let forked = Self::new();
        *forked.model.write().unwrap_or_else(|e| e.into_inner()) = self.model();
        *forked.catalog.write().unwrap_or_else(|e| e.into_inner()) = self
            .catalog
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        *forked.binding.write().unwrap_or_else(|e| e.into_inner()) = self.current_binding();
        Arc::new(forked)
    }
}
