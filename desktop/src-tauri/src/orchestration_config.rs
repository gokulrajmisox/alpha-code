//! Authoritative orchestration model configuration, per-agent model assignments,
//! favorites/recents persistence, and per-conversation model bindings.
//!
//! Persists atomically in `<alpha_home>/desktop-orchestration.json`.
//! Strictly separate from ALPHA VISION's independent model configuration in
//! `<alpha_home>/desktop-jarvis.json`. Never stores secrets or API keys.

use crate::agent_profiles::AgentRoleProfile;
use crate::execution_harness::MultiAgentNodeSpec;
use crate::execution_types::ExecutionRole;
use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::provider_adapter::build_http_adapter;
use crate::provider_registry::ProviderRegistryEntry;
use crate::secret_store::resolve_secret_by_env_name;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_RECENT_MODELS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentMode {
    /// Use the selected orchestrator model for every worker agent.
    #[default]
    Single,
    /// Use each agent profile's independently assigned provider and model.
    PerAgent,
    /// Explicitly opt-in automatic routing based on agent role profiles (never silent override).
    Auto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentModelEntry {
    pub provider_id: String,
    pub model_id: String,
    pub used_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationModelBinding {
    pub provider_id: String,
    pub model_id: String,
    #[serde(default)]
    pub orchestrator_provider_id: Option<String>,
    #[serde(default)]
    pub orchestrator_model_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OrchestrationConfig {
    #[serde(default)]
    pub orchestrator_provider_id: Option<String>,
    #[serde(default)]
    pub orchestrator_model_id: Option<String>,
    #[serde(default)]
    pub assignment_mode: AssignmentMode,
    #[serde(default = "default_preset")]
    pub preset: String, // "minimal" | "standard" | "full" | "custom"
    #[serde(default)]
    pub disabled_agent_ids: Vec<String>,
    #[serde(default)]
    pub favorite_models: Vec<String>, // "<provider_id>::<model_id>"
    #[serde(default)]
    pub recent_models: Vec<RecentModelEntry>,
    #[serde(default)]
    pub conversation_models: HashMap<String, ConversationModelBinding>,
}

fn default_preset() -> String {
    "standard".to_string()
}

impl Default for OrchestrationConfig {
    fn default() -> Self {
        Self {
            orchestrator_provider_id: None,
            orchestrator_model_id: None,
            assignment_mode: AssignmentMode::Single,
            preset: default_preset(),
            disabled_agent_ids: Vec::new(),
            favorite_models: Vec::new(),
            recent_models: Vec::new(),
            conversation_models: HashMap::new(),
        }
    }
}

pub fn config_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-orchestration.json")
}

pub fn load_orchestration_config(alpha_home: &Path) -> OrchestrationConfig {
    let Ok(raw) = fs::read_to_string(config_path(alpha_home)) else {
        return OrchestrationConfig::default();
    };
    serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn save_orchestration_config(
    alpha_home: &Path,
    cfg: &OrchestrationConfig,
) -> Result<OrchestrationConfig, String> {
    let mut clean = cfg.clone();
    clean.preset = match clean.preset.trim().to_ascii_lowercase().as_str() {
        "minimal" => "minimal".to_string(),
        "full" => "full".to_string(),
        "custom" => "custom".to_string(),
        _ => "standard".to_string(),
    };
    clean.disabled_agent_ids.sort();
    clean.disabled_agent_ids.dedup();
    clean.favorite_models.dedup();
    if clean.recent_models.len() > MAX_RECENT_MODELS {
        clean.recent_models.truncate(MAX_RECENT_MODELS);
    }
    // Keep provider and model paired cleanly (never leave an orphan model ID without provider).
    if clean
        .orchestrator_provider_id
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        clean.orchestrator_provider_id = None;
        clean.orchestrator_model_id = None;
    }
    write_json_atomic(&config_path(alpha_home), &clean)?;
    Ok(clean)
}

pub fn toggle_favorite(
    alpha_home: &Path,
    provider_id: &str,
    model_id: &str,
) -> Result<OrchestrationConfig, String> {
    let mut cfg = load_orchestration_config(alpha_home);
    let key = format!("{}::{}", provider_id.trim(), model_id.trim());
    if key == "::" {
        return Err("Provider and model ID are required.".to_string());
    }
    if let Some(pos) = cfg.favorite_models.iter().position(|k| k == &key) {
        cfg.favorite_models.remove(pos);
    } else {
        cfg.favorite_models.push(key);
    }
    save_orchestration_config(alpha_home, &cfg)
}

pub fn record_recent(
    alpha_home: &Path,
    provider_id: &str,
    model_id: &str,
) -> Result<OrchestrationConfig, String> {
    let p = provider_id.trim();
    let m = model_id.trim();
    if p.is_empty() || m.is_empty() {
        return Ok(load_orchestration_config(alpha_home));
    }
    let mut cfg = load_orchestration_config(alpha_home);
    cfg.recent_models
        .retain(|r| !(r.provider_id == p && r.model_id == m));
    cfg.recent_models.insert(
        0,
        RecentModelEntry {
            provider_id: p.to_string(),
            model_id: m.to_string(),
            used_at_ms: chrono::Utc::now().timestamp_millis(),
        },
    );
    if cfg.recent_models.len() > MAX_RECENT_MODELS {
        cfg.recent_models.truncate(MAX_RECENT_MODELS);
    }
    save_orchestration_config(alpha_home, &cfg)
}

pub fn bind_conversation_model(
    alpha_home: &Path,
    conversation_id: &str,
    binding: ConversationModelBinding,
) -> Result<OrchestrationConfig, String> {
    let cid = conversation_id.trim();
    if cid.is_empty() {
        return Err("Conversation ID cannot be empty.".to_string());
    }
    let mut cfg = load_orchestration_config(alpha_home);
    cfg.conversation_models.insert(cid.to_string(), binding);
    save_orchestration_config(alpha_home, &cfg)
}

fn resolve_entry_and_key<'a>(
    provider_id: &str,
    key_env_override: Option<&str>,
    registry: &'a [ProviderRegistryEntry],
    legacy_secrets: &Path,
    role_label: &str,
) -> Result<(&'a ProviderRegistryEntry, Option<String>), String> {
    let entry = registry
        .iter()
        .find(|r| r.id == provider_id)
        .ok_or_else(|| {
            format!("Provider '{provider_id}' assigned to {role_label} is not available in the provider registry.")
        })?;
    if entry.local {
        return Ok((entry, None));
    }
    let key_env = key_env_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&entry.env_var);
    let key = resolve_secret_by_env_name(key_env, legacy_secrets).or_else(|| {
        entry
            .fallback_env_var
            .as_deref()
            .and_then(|fv| resolve_secret_by_env_name(fv, legacy_secrets))
    });
    if key.is_none() {
        return Err(format!(
            "No API key configured for provider '{}' ({key_env}) assigned to {role_label}.",
            entry.name
        ));
    }
    Ok((entry, key))
}

fn active_worker_roles(preset: &str) -> Vec<(&'static str, ExecutionRole)> {
    match preset.trim().to_ascii_lowercase().as_str() {
        "minimal" => vec![("developer", ExecutionRole::Coder)],
        "full" => vec![
            ("research", ExecutionRole::Researcher),
            ("developer", ExecutionRole::Coder),
            ("reviewer", ExecutionRole::Reviewer),
            ("tester", ExecutionRole::Tester),
        ],
        _ => vec![
            ("developer", ExecutionRole::Coder),
            ("reviewer", ExecutionRole::Reviewer),
        ],
    }
}

/// Build an orchestration DAG strictly honoring the user's selected Orchestrator Model,
/// per-agent model assignments, assignment mode, preset, and `disabled_agent_ids`.
/// Never silently substitutes a hardcoded model or runs a disabled agent.
pub fn build_orchestrated_multi_agent_nodes(
    prompt: &str,
    orch_cfg: &OrchestrationConfig,
    fallback_provider_id: &str,
    fallback_model_id: &str,
    profiles: &[AgentRoleProfile],
    registry: &[ProviderRegistryEntry],
    legacy_secrets: &Path,
) -> Result<(String, String, Vec<MultiAgentNodeSpec>), String> {
    let orch_pid = orch_cfg
        .orchestrator_provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_provider_id)
        .to_string();
    let (orch_entry, orch_key) =
        resolve_entry_and_key(&orch_pid, None, registry, legacy_secrets, "orchestrator")?;
    let orch_model = orch_cfg
        .orchestrator_model_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            (!fallback_model_id.trim().is_empty() && orch_pid == fallback_provider_id)
                .then_some(fallback_model_id.trim())
        })
        .or_else(|| orch_entry.selected_model.as_deref().filter(|s| !s.trim().is_empty()))
        .unwrap_or(&orch_entry.default_model)
        .to_string();

    let orch_adapter = build_http_adapter(orch_entry, orch_key).map_err(|e| e.message())?;
    let mut nodes = Vec::new();

    // Stage 1: Real Orchestrator Planning Node (always runs on selected Orchestrator Model).
    nodes.push(MultiAgentNodeSpec {
        id: "orchestrator-plan".to_string(),
        role: ExecutionRole::Planner,
        provider: std::sync::Arc::clone(&orch_adapter),
        model: orch_model.clone(),
        instruction: format!(
            "You are the Orchestrator Model ({orch_pid}/{orch_model}). Analyze task complexity, produce a concise structured execution plan with clear acceptance checks, and outline what delegated workers should execute:\n\n{prompt}"
        ),
        depends_on: Vec::new(),
        required: true,
        allowed_tools: vec!["read_file".to_string(), "list_dir".to_string(), "search_files".to_string()],
    });

    // Stage 2: Delegated Worker Nodes (strictly respecting disabled_agent_ids & assignment_mode).
    let mut worker_ids = Vec::new();
    for (id, role) in active_worker_roles(&orch_cfg.preset) {
        if orch_cfg.disabled_agent_ids.iter().any(|d| d == id || d == role.as_str()) {
            continue;
        }
        let profile = profiles
            .iter()
            .find(|p| p.id == id || p.role == role.as_str());
        let (worker_adapter, worker_model, worker_pid) = match orch_cfg.assignment_mode {
            AssignmentMode::Single => (
                std::sync::Arc::clone(&orch_adapter),
                orch_model.clone(),
                orch_pid.clone(),
            ),
            AssignmentMode::PerAgent | AssignmentMode::Auto => {
                if let Some(prof) = profile {
                    let pid = prof.provider.trim();
                    let (entry, key) = resolve_entry_and_key(
                        pid,
                        prof.api_key_ref.as_deref(),
                        registry,
                        legacy_secrets,
                        &format!("agent '{}'", prof.name),
                    )?;
                    let model = if !prof.model.trim().is_empty() {
                        prof.model.trim().to_string()
                    } else {
                        entry
                            .selected_model
                            .clone()
                            .unwrap_or_else(|| entry.default_model.clone())
                    };
                    let adapter = build_http_adapter(entry, key).map_err(|e| e.message())?;
                    (adapter, model, pid.to_string())
                } else {
                    (
                        std::sync::Arc::clone(&orch_adapter),
                        orch_model.clone(),
                        orch_pid.clone(),
                    )
                }
            }
        };
        let allowed_tools = profile
            .map(|p| p.tool_permissions.clone())
            .unwrap_or_default();
        let instruction = match role {
            ExecutionRole::Researcher => format!(
                "Worker agent (research, model={worker_pid}/{worker_model}). Gather relevant workspace facts, files, and constraints for:\n\n{prompt}"
            ),
            ExecutionRole::Coder => format!(
                "Worker agent (developer, model={worker_pid}/{worker_model}). Propose or implement concrete, minimal, verified changes for:\n\n{prompt}"
            ),
            ExecutionRole::Reviewer => format!(
                "Worker agent (reviewer, model={worker_pid}/{worker_model}). Review outputs for correctness, edge cases, regressions, and security issues for:\n\n{prompt}"
            ),
            ExecutionRole::Tester => format!(
                "Worker agent (tester, model={worker_pid}/{worker_model}). Identify concrete test cases, verification steps, and failure modes for:\n\n{prompt}"
            ),
            _ => prompt.to_string(),
        };
        worker_ids.push(id.to_string());
        nodes.push(MultiAgentNodeSpec {
            id: id.to_string(),
            role,
            provider: worker_adapter,
            model: worker_model,
            instruction,
            depends_on: vec!["orchestrator-plan".to_string()],
            required: false,
            allowed_tools,
        });
    }

    // Stage 3: Real Orchestrator Synthesis / Evaluation Node (uses selected Orchestrator Model).
    let synth_deps = if worker_ids.is_empty() {
        vec!["orchestrator-plan".to_string()]
    } else {
        worker_ids
    };
    nodes.push(MultiAgentNodeSpec {
        id: "orchestrator-synthesize".to_string(),
        role: ExecutionRole::Executor,
        provider: orch_adapter,
        model: orch_model.clone(),
        instruction: format!(
            "You are the Orchestrator Model ({orch_pid}/{orch_model}). Evaluate the completed worker results against the plan, flag any gaps or failures honestly, and synthesize the final answer for:\n\n{prompt}"
        ),
        depends_on: synth_deps,
        required: true,
        allowed_tools: Vec::new(),
    });

    Ok((orch_pid, orch_model, nodes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_profiles::default_agent_profiles;
    use crate::provider_registry::ProviderCapabilities;
    use uuid::Uuid;

    fn mock_entry(id: &str, model: &str, local: bool) -> ProviderRegistryEntry {
        ProviderRegistryEntry {
            id: id.to_string(),
            name: id.to_string(),
            description: String::new(),
            base_url: "http://127.0.0.1:9999/v1".to_string(),
            protocol: "openai_compatible".to_string(),
            env_var: if local { String::new() } else { format!("{}_KEY", id.to_uppercase()) },
            fallback_env_var: None,
            default_model: model.to_string(),
            selected_model: None,
            manual_models: Vec::new(),
            configured: true,
            local,
            custom: false,
            shadowed_builtin: false,
            capabilities: ProviderCapabilities {
                streaming: true,
                tool_calling: true,
                vision: false,
                structured_output: false,
                context_window: 32768,
                output_limit: 4096,
            },
        }
    }

    #[test]
    fn single_and_per_agent_modes_and_disabled_agents() {
        let reg = vec![
            mock_entry("prov-a", "model-a", true),
            mock_entry("prov-b", "model-b", true),
            mock_entry("prov-c", "model-c", true),
        ];
        let mut profiles = default_agent_profiles();
        for p in &mut profiles {
            if p.id == "developer" {
                p.provider = "prov-b".to_string();
                p.model = "model-b".to_string();
            } else if p.id == "reviewer" {
                p.provider = "prov-c".to_string();
                p.model = "model-c".to_string();
            }
        }
        let empty_secrets = std::env::temp_dir().join("nonexistent-secrets.env");

        // 1. Single mode forces orchestrator model across all active nodes.
        let cfg_single = OrchestrationConfig {
            orchestrator_provider_id: Some("prov-a".to_string()),
            orchestrator_model_id: Some("model-a".to_string()),
            assignment_mode: AssignmentMode::Single,
            preset: "standard".to_string(),
            disabled_agent_ids: Vec::new(),
            ..Default::default()
        };
        let (pid, mid, nodes) = build_orchestrated_multi_agent_nodes(
            "build feature",
            &cfg_single,
            "prov-a",
            "model-a",
            &profiles,
            &reg,
            &empty_secrets,
        )
        .unwrap();
        assert_eq!(pid, "prov-a");
        assert_eq!(mid, "model-a");
        assert!(nodes.iter().all(|n| n.model == "model-a"));
        assert_eq!(nodes.len(), 4); // plan + developer + reviewer + synthesize

        // 2. Per-agent mode assigns distinct models AND strictly skips disabled reviewer!
        let cfg_per = OrchestrationConfig {
            orchestrator_provider_id: Some("prov-a".to_string()),
            orchestrator_model_id: Some("model-a".to_string()),
            assignment_mode: AssignmentMode::PerAgent,
            preset: "standard".to_string(),
            disabled_agent_ids: vec!["reviewer".to_string()],
            ..Default::default()
        };
        let (_, _, nodes2) = build_orchestrated_multi_agent_nodes(
            "build feature",
            &cfg_per,
            "prov-a",
            "model-a",
            &profiles,
            &reg,
            &empty_secrets,
        )
        .unwrap();
        assert!(!nodes2.iter().any(|n| n.id == "reviewer"));
        let dev = nodes2.iter().find(|n| n.id == "developer").unwrap();
        assert_eq!(dev.model, "model-b");
        let plan = nodes2.iter().find(|n| n.id == "orchestrator-plan").unwrap();
        assert_eq!(plan.model, "model-a");
        let synth = nodes2.iter().find(|n| n.id == "orchestrator-synthesize").unwrap();
        assert_eq!(synth.model, "model-a");
    }

    #[test]
    fn favorites_recents_and_conversation_bindings_persist() {
        let dir = std::env::temp_dir().join(format!("alpha-orch-test-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        toggle_favorite(&dir, "groq", "llama-3.3-70b-versatile").unwrap();
        record_recent(&dir, "groq", "llama-3.3-70b-versatile").unwrap();
        bind_conversation_model(
            &dir,
            "conv-1",
            ConversationModelBinding {
                provider_id: "groq".to_string(),
                model_id: "llama-3.3-70b-versatile".to_string(),
                orchestrator_provider_id: Some("openai".to_string()),
                orchestrator_model_id: Some("gpt-5".to_string()),
            },
        )
        .unwrap();

        let loaded = load_orchestration_config(&dir);
        assert_eq!(loaded.favorite_models, vec!["groq::llama-3.3-70b-versatile"]);
        assert_eq!(loaded.recent_models.len(), 1);
        assert_eq!(
            loaded.conversation_models.get("conv-1").unwrap().orchestrator_model_id.as_deref(),
            Some("gpt-5")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
