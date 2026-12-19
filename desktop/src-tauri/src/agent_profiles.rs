//! Configurable multi-agent role profiles persisted in `<alpha_home>/desktop-agent-profiles.json`.
//!
//! Stores references (`api_key_ref` env var names) only — NEVER secret values.

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentRoleProfile {
    pub id: String,
    pub name: String,
    pub role: String,
    pub provider: String,
    pub model: String,
    pub api_key_ref: Option<String>,
    pub temperature: f32,
    pub context_budget: u64,
    pub output_budget: u64,
    pub tool_permissions: Vec<String>,
    pub mcp_permissions: Vec<String>,
    pub max_retries: u32,
    pub fallback_models: Vec<String>,
}

pub fn default_agent_profiles() -> Vec<AgentRoleProfile> {
    vec![
        AgentRoleProfile {
            id: "planner".to_string(),
            name: "Planner".to_string(),
            role: "planner".to_string(),
            provider: "ollama".to_string(),
            model: "qwen2.5-coder".to_string(),
            api_key_ref: None,
            temperature: 0.2,
            context_budget: 64_000,
            output_budget: 4_096,
            tool_permissions: vec!["read_file".to_string(), "plan".to_string()],
            mcp_permissions: Vec::new(),
            max_retries: 2,
            fallback_models: Vec::new(),
        },
        AgentRoleProfile {
            id: "architect".to_string(),
            name: "Architect".to_string(),
            role: "architect".to_string(),
            provider: "ollama".to_string(),
            model: "qwen2.5-coder".to_string(),
            api_key_ref: None,
            temperature: 0.2,
            context_budget: 96_000,
            output_budget: 8_192,
            tool_permissions: vec!["read_file".to_string(), "search".to_string()],
            mcp_permissions: Vec::new(),
            max_retries: 2,
            fallback_models: Vec::new(),
        },
        AgentRoleProfile {
            id: "research".to_string(),
            name: "Research".to_string(),
            role: "research".to_string(),
            provider: "ollama".to_string(),
            model: "qwen2.5-coder".to_string(),
            api_key_ref: None,
            temperature: 0.1,
            context_budget: 64_000,
            output_budget: 4_096,
            tool_permissions: vec!["read_file".to_string(), "search".to_string()],
            mcp_permissions: Vec::new(),
            max_retries: 2,
            fallback_models: Vec::new(),
        },
        AgentRoleProfile {
            id: "developer".to_string(),
            name: "Developer".to_string(),
            role: "developer".to_string(),
            provider: "ollama".to_string(),
            model: "qwen2.5-coder".to_string(),
            api_key_ref: None,
            temperature: 0.2,
            context_budget: 128_000,
            output_budget: 8_192,
            tool_permissions: vec![
                "read_file".to_string(),
                "edit_file".to_string(),
                "run_tests".to_string(),
            ],
            mcp_permissions: Vec::new(),
            max_retries: 3,
            fallback_models: Vec::new(),
        },
        AgentRoleProfile {
            id: "reviewer".to_string(),
            name: "Reviewer".to_string(),
            role: "reviewer".to_string(),
            provider: "ollama".to_string(),
            model: "qwen2.5-coder".to_string(),
            api_key_ref: None,
            temperature: 0.1,
            context_budget: 96_000,
            output_budget: 4_096,
            tool_permissions: vec!["read_file".to_string(), "git_diff".to_string()],
            mcp_permissions: Vec::new(),
            max_retries: 1,
            fallback_models: Vec::new(),
        },
        AgentRoleProfile {
            id: "vision".to_string(),
            name: "Vision Operator".to_string(),
            role: "vision".to_string(),
            provider: "ollama".to_string(),
            model: "qwen2.5-vl".to_string(),
            api_key_ref: None,
            temperature: 0.0,
            context_budget: 32_000,
            output_budget: 2_048,
            tool_permissions: vec!["vision_observe".to_string(), "vision_act_gated".to_string()],
            mcp_permissions: vec!["alpha-vision".to_string()],
            max_retries: 1,
            fallback_models: Vec::new(),
        },
    ]
}

pub fn load_agent_profiles(path: &Path) -> Vec<AgentRoleProfile> {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_else(|_| default_agent_profiles()),
        Err(_) => default_agent_profiles(),
    }
}

pub fn save_agent_profile_to(path: &Path, mut profile: AgentRoleProfile) -> Result<Vec<AgentRoleProfile>, String> {
    profile.id = profile.id.trim().to_ascii_lowercase().replace(' ', "-");
    profile.name = profile.name.trim().to_string();
    profile.role = profile.role.trim().to_ascii_lowercase();
    if profile.id.is_empty() || profile.name.is_empty() || profile.provider.trim().is_empty() {
        return Err("Profile id, name, and provider are required.".to_string());
    }
    if profile.temperature < 0.0 || profile.temperature > 2.0 {
        return Err("Temperature must be between 0.0 and 2.0.".to_string());
    }
    if let Some(ref key_ref) = profile.api_key_ref {
        let trimmed = key_ref.trim();
        if !trimmed.is_empty() && !crate::secret_store::is_safe_env_var_name(trimmed) {
            return Err(
                "api_key_ref must be an uppercase environment variable name (e.g. OPENAI_API_KEY), never a secret value."
                    .to_string(),
            );
        }
    }
    let mut list = load_agent_profiles(path);
    list.retain(|p| p.id != profile.id);
    list.push(profile);
    write_json_atomic(path, &list)?;
    Ok(list)
}

pub fn remove_agent_profile_from(path: &Path, profile_id: &str) -> Result<Vec<AgentRoleProfile>, String> {
    let mut list = load_agent_profiles(path);
    let before = list.len();
    list.retain(|p| p.id != profile_id);
    if list.len() == before {
        return Err(format!("Agent profile '{profile_id}' not found."));
    }
    write_json_atomic(path, &list)?;
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn rejects_secret_value_in_api_key_ref_and_persists_profiles() {
        let dir = std::env::temp_dir().join(format!("alpha-profiles-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("desktop-agent-profiles.json");

        let mut bad = default_agent_profiles()[0].clone();
        bad.api_key_ref = Some("sk-not-allowed-secret".to_string());
        assert!(save_agent_profile_to(&path, bad).is_err());

        let mut bad_hf = default_agent_profiles()[0].clone();
        bad_hf.api_key_ref = Some("hf_notAllowedSecret".to_string());
        assert!(save_agent_profile_to(&path, bad_hf).is_err());

        let mut bad_gsk = default_agent_profiles()[0].clone();
        bad_gsk.api_key_ref = Some("gsk_notAllowedSecret".to_string());
        assert!(save_agent_profile_to(&path, bad_gsk).is_err());

        let mut custom = default_agent_profiles()[3].clone();
        custom.provider = "anthropic".to_string();
        custom.model = "claude-sonnet-4-5".to_string();
        custom.api_key_ref = Some("ANTHROPIC_API_KEY".to_string());
        save_agent_profile_to(&path, custom).unwrap();

        let loaded = load_agent_profiles(&path);
        let dev = loaded.iter().find(|p| p.id == "developer").unwrap();
        assert_eq!(dev.provider, "anthropic");
        assert_eq!(dev.api_key_ref.as_deref(), Some("ANTHROPIC_API_KEY"));

        let _ = fs::remove_dir_all(&dir);
    }
}
