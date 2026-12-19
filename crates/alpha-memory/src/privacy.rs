use crate::types::{ExclusionRule, MemoryCategory, PrivacySettings};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

pub fn builtin_exclusions() -> Vec<ExclusionRule> {
    let entries: &[(&str, &str)] = &[
        (".git", "VCS internals"),
        ("node_modules", "Dependency cache"),
        ("target", "Rust build artifacts"),
        ("dist", "Generated frontend bundle"),
        ("build", "Build output"),
        (".next", "Next.js build cache"),
        (".venv", "Python virtualenv"),
        ("venv", "Python virtualenv"),
        ("__pycache__", "Python bytecode cache"),
        (".cargo", "Cargo cache"),
        (".env", "Environment secrets"),
        (".env.*", "Environment secrets"),
        ("*.pem", "Private key / certificate material"),
        ("*.key", "Private key material"),
        ("*.p12", "PKCS12 certificate/key"),
        ("*.pfx", "PFX certificate/key"),
        ("id_rsa*", "SSH private key"),
        ("id_ed25519*", "SSH private key"),
        ("*.jks", "Java keystore"),
        ("*.kdbx", "Password database"),
        ("credentials.json", "Credential file"),
        ("desktop-secrets.env", "Legacy desktop secret file"),
        ("*.exe", "Generated binary"),
        ("*.dll", "Generated binary"),
        ("*.so", "Generated binary"),
        ("*.dylib", "Generated binary"),
        ("*.pdb", "Debug symbols"),
        ("*.db", "Binary database"),
        ("*.db-wal", "Database WAL"),
        ("*.db-shm", "Database shared memory"),
        ("*.sqlite", "Binary database"),
        ("*.sqlite3", "Binary database"),
        ("*.zip", "Archive"),
        ("*.tar.gz", "Archive"),
        ("*.png", "Binary image"),
        ("*.jpg", "Binary image"),
        ("*.jpeg", "Binary image"),
        ("*.webp", "Binary image"),
        ("*.ico", "Binary icon"),
        ("*.woff", "Binary font"),
        ("*.woff2", "Binary font"),
        ("*.pdf", "Binary document"),
        ("*.lock", "Lockfile noise"),
        ("package-lock.json", "Generated dependency lockfile"),
    ];
    entries
        .iter()
        .enumerate()
        .map(|(i, (pattern, reason))| ExclusionRule {
            id: format!("builtin-{i}"),
            project_id: None,
            pattern: (*pattern).to_string(),
            reason: (*reason).to_string(),
            built_in: true,
        })
        .collect()
}

pub fn glob_matches(pattern: &str, path: &str) -> bool {
    let p = pattern.trim().trim_matches('/').replace('\\', "/");
    if p.is_empty() {
        return false;
    }
    let normalized = path.trim_start_matches("./").replace('\\', "/");
    let lower_p = p.to_ascii_lowercase();
    let lower_path = normalized.to_ascii_lowercase();

    // Check segment-level exact/glob match if pattern has no slash.
    if !lower_p.contains('/') {
        for segment in lower_path.split('/') {
            if wildcard_eq(&lower_p, segment) {
                return true;
            }
        }
        return false;
    }

    // Match full relative path or prefix directory.
    if wildcard_eq(&lower_p, &lower_path) {
        return true;
    }
    lower_path.starts_with(&format!("{lower_p}/"))
}

fn wildcard_eq(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_ti = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_ti += 1;
            ti = match_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub struct GitignoreMatcher {
    rules: Vec<(bool, String)>,
}

impl GitignoreMatcher {
    pub fn from_repo_root(root: &Path) -> Self {
        let mut rules = Vec::new();
        let path = root.join(".gitignore");
        if let Ok(raw) = fs::read_to_string(path) {
            let content = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                if let Some(neg) = trimmed.strip_prefix('!') {
                    let pat = neg.trim();
                    if !pat.is_empty() {
                        rules.push((true, pat.to_string()));
                    }
                } else {
                    rules.push((false, trimmed.to_string()));
                }
            }
        }
        Self { rules }
    }

    pub fn is_ignored(&self, rel_path: &str) -> bool {
        let mut ignored = false;
        for (negated, pat) in &self.rules {
            if glob_matches(pat, rel_path) {
                ignored = !*negated;
            }
        }
        ignored
    }
}

pub fn is_excluded_path(
    rel_path: &str,
    gitignore: Option<&GitignoreMatcher>,
    extra_rules: &[ExclusionRule],
) -> Option<String> {
    for rule in builtin_exclusions() {
        if glob_matches(&rule.pattern, rel_path) {
            return Some(format!("built-in exclusion ({}): {}", rule.pattern, rule.reason));
        }
    }
    for rule in extra_rules {
        if glob_matches(&rule.pattern, rel_path) {
            return Some(format!("exclusion rule ({}): {}", rule.pattern, rule.reason));
        }
    }
    if let Some(gi) = gitignore {
        if gi.is_ignored(rel_path) {
            return Some(".gitignore rule".to_string());
        }
    }
    None
}

fn secret_regexes() -> &'static Vec<(&'static str, Regex)> {
    static PATTERNS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        vec![
            (
                "private_key_block",
                Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----").unwrap(),
            ),
            (
                "bearer_token",
                Regex::new(r"(?i)(Bearer\s+)[A-Za-z0-9\-._~+/=]{16,}").unwrap(),
            ),
            (
                "kv_secret",
                Regex::new(r#"(?im)((?:API_KEY|SECRET_KEY|ACCESS_TOKEN|AUTH_TOKEN|PASSWORD|CLIENT_SECRET|PRIVATE_KEY)\s*[:=]\s*["']?)[^\s"';,]{8,}"#).unwrap(),
            ),
            (
                "token_prefix",
                Regex::new(r"\b(sk-[A-Za-z0-9_\-]{12,}|ghp_[A-Za-z0-9]{16,}|gho_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{20,}|AIza[0-9A-Za-z_\-]{20,}|AKIA[0-9A-Z]{16}|xox[baprs]-[A-Za-z0-9\-]{12,}|fgd_[A-Za-z0-9_\-]{12,}|fga_[A-Za-z0-9_\-]{12,})\b").unwrap(),
            ),
        ]
    })
}

pub fn contains_secret_material(text: &str) -> bool {
    secret_regexes().iter().any(|(_, re)| re.is_match(text))
}

/// Redact sensitive secrets before persisting text or sending to any embedding provider.
/// Returns `(redacted_text, did_redact)`.
pub fn redact_secrets(text: &str) -> (String, bool) {
    let mut out = text.to_string();
    let mut changed = false;
    for (name, re) in secret_regexes() {
        if !re.is_match(&out) {
            continue;
        }
        changed = true;
        out = match *name {
            "private_key_block" => re
                .replace_all(&out, "[REDACTED_PRIVATE_KEY]")
                .into_owned(),
            "bearer_token" => re.replace_all(&out, "${1}[REDACTED_TOKEN]").into_owned(),
            "kv_secret" => re.replace_all(&out, "${1}[REDACTED_SECRET]").into_owned(),
            _ => re.replace_all(&out, "[REDACTED_SECRET]").into_owned(),
        };
    }
    (out, changed)
}

pub fn check_storage_permission(
    category: MemoryCategory,
    user_approved: bool,
    settings: &PrivacySettings,
) -> Result<(), String> {
    if category == MemoryCategory::Episodic && !settings.store_episodic {
        return Err("Episodic memory storage is disabled in privacy settings.".to_string());
    }
    if category == MemoryCategory::Preference
        && settings.store_preferences_explicit_only
        && !user_approved
    {
        return Err(
            "Preference memories require explicit user approval under current privacy settings."
                .to_string(),
        );
    }
    Ok(())
}

pub fn check_remote_embedding_allowed(
    endpoint_is_loopback: bool,
    settings: &PrivacySettings,
) -> Result<(), String> {
    if endpoint_is_loopback {
        return Ok(());
    }
    if settings.local_only {
        return Err(
            "Remote embedding call blocked because local-only privacy mode is enabled.".to_string(),
        );
    }
    if !settings.allow_remote_embeddings {
        return Err(
            "Remote embedding call blocked because remote embeddings are disabled in privacy settings."
                .to_string(),
        );
    }
    Ok(())
}

pub fn is_loopback_endpoint(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("https://localhost")
}
