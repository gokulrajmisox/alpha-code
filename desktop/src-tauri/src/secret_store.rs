use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

const KEYRING_SERVICE: &str = "dev.alphacode.desktop";

pub const SUPPORTED_PROVIDER_ENVS: [(&str, &str); 12] = [
    ("anthropic", "ANTHROPIC_API_KEY"),
    ("openai", "OPENAI_API_KEY"),
    ("gemini", "GEMINI_API_KEY"),
    ("openrouter", "OPENROUTER_API_KEY"),
    ("deepseek", "DEEPSEEK_API_KEY"),
    ("mistral", "MISTRAL_API_KEY"),
    ("groq", "GROQ_API_KEY"),
    ("together", "TOGETHER_API_KEY"),
    ("fireworks", "FIREWORKS_API_KEY"),
    ("huggingface", "HF_TOKEN"),
    ("zai", "ZAI_API_KEY"),
    ("nararouter", "NARAROUTER_API_KEY"),
];

pub fn env_var_for_provider(provider_id: &str) -> Result<&'static str, String> {
    SUPPORTED_PROVIDER_ENVS
        .iter()
        .find(|(id, _)| *id == provider_id)
        .map(|(_, env)| *env)
        .ok_or_else(|| format!("Unsupported provider: {provider_id}"))
}

pub fn is_safe_env_var_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

pub fn validate_api_key(api_key: &str) -> Result<String, String> {
    let clean = api_key.trim();
    if clean.is_empty() || clean.contains('\n') || clean.contains('\r') || clean.contains('\0') {
        return Err("Invalid API key format.".to_string());
    }
    Ok(clean.to_string())
}

/// Read legacy plaintext `desktop-secrets.env` without ever modifying or deleting it.
pub fn read_legacy_env_map(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key.to_string(), val.to_string());
            }
        }
    }
    map
}

pub fn legacy_secret_keys(path: &Path) -> HashSet<String> {
    read_legacy_env_map(path).into_keys().collect()
}

pub fn save_secret_to_keyring(env_name: &str, secret: &str) -> Result<(), String> {
    let clean = validate_api_key(secret)?;
    let entry = keyring::Entry::new(KEYRING_SERVICE, env_name)
        .map_err(|e| format!("OS credential vault unavailable: {e}"))?;
    entry
        .set_password(&clean)
        .map_err(|e| format!("Could not store credential in OS vault: {e}"))
}

pub fn delete_secret_from_keyring(env_name: &str) -> Result<(), String> {
    if !is_safe_env_var_name(env_name) {
        return Err(format!("Invalid credential reference name: {env_name}"));
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, env_name)
        .map_err(|e| format!("OS credential vault unavailable: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Could not remove credential from OS vault: {e}")),
    }
}

pub fn get_secret_from_keyring(env_name: &str) -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, env_name).ok()?;
    entry.get_password().ok().filter(|v| !v.trim().is_empty())
}

pub fn keyring_has_secret(env_name: &str) -> bool {
    get_secret_from_keyring(env_name).is_some()
}

pub fn resolve_secret_by_env_name(env_name: &str, legacy_path: &Path) -> Option<String> {
    if !is_safe_env_var_name(env_name) {
        return None;
    }
    if let Ok(val) = std::env::var(env_name) {
        if !val.trim().is_empty() {
            return Some(val);
        }
    }
    if let Some(secret) = get_secret_from_keyring(env_name) {
        return Some(secret);
    }
    let legacy = read_legacy_env_map(legacy_path);
    legacy.get(env_name).cloned().filter(|v| !v.trim().is_empty())
}

/// Resolve all stored provider secrets (OS credential vault first, then read-only legacy fallback)
/// for injection into spawned `alpha` child processes via environment variables.
/// Values are never logged, persisted to disk, or returned to the frontend.
pub fn resolve_provider_env_for_spawn(legacy_path: &Path) -> Vec<(String, String)> {
    resolve_provider_env_with_extra(legacy_path, &[])
}

pub fn resolve_provider_env_with_extra(
    legacy_path: &Path,
    extra_env_names: &[String],
) -> Vec<(String, String)> {
    let legacy = read_legacy_env_map(legacy_path);
    let mut pairs = Vec::new();
    let mut seen = HashSet::new();
    for (_, env_name) in SUPPORTED_PROVIDER_ENVS {
        if !seen.insert(env_name.to_string()) {
            continue;
        }
        // Respect explicit process env if already provided by the user.
        if std::env::var(env_name)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(secret) = get_secret_from_keyring(env_name) {
            pairs.push((env_name.to_string(), secret));
        } else if let Some(secret) = legacy.get(env_name) {
            pairs.push((env_name.to_string(), secret.clone()));
        }
    }
    for env_name in extra_env_names {
        let trimmed = env_name.trim();
        if !is_safe_env_var_name(trimmed) || !seen.insert(trimmed.to_string()) {
            continue;
        }
        if std::env::var(trimmed)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(secret) = get_secret_from_keyring(trimmed) {
            pairs.push((trimmed.to_string(), secret));
        } else if let Some(secret) = legacy.get(trimmed) {
            pairs.push((trimmed.to_string(), secret.clone()));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn validates_and_rejects_bad_keys() {
        assert!(validate_api_key("").is_err());
        assert!(validate_api_key("   ").is_err());
        assert!(validate_api_key("abc\ndef").is_err());
        assert!(validate_api_key("abc\rdef").is_err());
        assert!(validate_api_key("abc\0def").is_err());
        assert_eq!(validate_api_key("  valid-token  ").unwrap(), "valid-token");
    }

    #[test]
    fn reads_legacy_env_read_only_without_deletion() {
        let dir = std::env::temp_dir().join(format!(
            "alpha-desktop-secret-test-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("desktop-secrets.env");
        fs::write(&file, "# comment\nOPENAI_API_KEY=dummy_test_value\nEMPTY=\n").unwrap();

        let keys = legacy_secret_keys(&file);
        assert!(keys.contains("OPENAI_API_KEY"));
        assert!(!keys.contains("EMPTY"));
        assert!(file.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn maps_supported_providers_only() {
        assert_eq!(env_var_for_provider("openai").unwrap(), "OPENAI_API_KEY");
        assert!(env_var_for_provider("unknown").is_err());
    }
}
