//! Shared TUI parity services for Alpha Code Desktop:
//! - BOM-safe, comment-preserving, atomic `~/.alpha/config.toml` read/patch
//! - Secret-free configuration export & import
//! - Shared `SKILL.md` discovery & custom skill creation
//! - Boundary-guarded & baseline-deny-protected (`FG-P001`–`FG-P008`) workspace file CRUD
//! - Real Git diff, status, stage/unstage, and commit operations
//! - Official provider CLI/OAuth login launcher

use crate::mcp_config::strip_utf8_bom;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlphaConfigSnapshot {
    pub path: String,
    pub exists: bool,
    pub memory: bool,
    pub swarm: bool,
    pub auto_poke: bool,
    pub autoreview: bool,
    pub autojudge: bool,
    pub compaction_mode: String,
    pub anthropic_cache_ttl_1h: bool,
    pub default_provider: String,
    pub default_model: String,
    pub theme: String,
    pub diff_mode: String,
    pub queue_mode: String,
    pub show_thinking: bool,
    pub tool_call_details: bool,
    pub latex_rendering: String,
    pub swarm_model: String,
    pub autoreview_model: String,
    pub autojudge_model: String,
    pub memory_model: String,
    pub raw_sections: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfigPatchEntry {
    pub section: String,
    pub key: String,
    pub value: String, // TOML literal: "true", "false", "123", "\"text\""
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredSkill {
    pub name: String,
    pub description: String,
    pub scope: String, // "workspace" | "global"
    pub source: String,
    pub path: String,
    pub allowed_tools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitDiffSnapshot {
    pub branch: String,
    pub status_lines: Vec<String>,
    pub files: Vec<GitChangedFile>,
    pub diff: String,
    pub recent_commits: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitChangedFile {
    pub path: String,
    pub index_status: String,
    pub worktree_status: String,
    pub staged: bool,
    pub unstaged: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitBranchList {
    pub current: String,
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitWorktreeEntry {
    pub path: String,
    pub head: String,
    pub branch: String,
    pub bare: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceSearchHit {
    pub path: String,
    pub line_number: usize,
    pub line_text: String,
}

fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let tmp = path.with_file_name(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        Uuid::new_v4().simple()
    ));
    let res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp).map_err(|e| format!("create temp failed: {e}"))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("write temp failed: {e}"))?;
        f.sync_all().map_err(|e| format!("sync temp failed: {e}"))?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("rename failed: {e}"));
    }
    Ok(())
}

/// Minimal section/key TOML parser preserving raw string values without external crates.
pub fn parse_toml_sections(raw: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current = String::new();
    for line in strip_utf8_bom(raw).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") && trimmed.ends_with(']') {
            current = trimmed[1..trimmed.len() - 1].trim().to_string();
            sections.entry(current.clone()).or_default();
            continue;
        }
        if trimmed.starts_with("[[") {
            // Skip array-of-tables keys during flat patch reads while keeping them intact on disk.
            current = format!("__array__:{}", trimmed);
            continue;
        }
        if current.starts_with("__array__:") {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let val = strip_inline_toml_comment(v.trim()).trim().to_string();
            sections.entry(current.clone()).or_default().insert(key, val);
        }
    }
    sections
}

fn strip_inline_toml_comment(val: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in val.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        if !in_single && ch == '"' {
            in_double = !in_double;
        } else if !in_double && ch == '\'' {
            in_single = !in_single;
        } else if !in_double && !in_single && ch == '#' {
            return &val[..idx];
        }
    }
    val
}

fn unquote_toml(v: &str) -> String {
    let t = v.trim();
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn get_bool(sections: &BTreeMap<String, BTreeMap<String, String>>, sec: &str, key: &str, fallback: bool) -> bool {
    sections
        .get(sec)
        .and_then(|m| m.get(key))
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(fallback)
}

fn get_str(sections: &BTreeMap<String, BTreeMap<String, String>>, sec: &str, key: &str, fallback: &str) -> String {
    sections
        .get(sec)
        .and_then(|m| m.get(key))
        .map(|v| unquote_toml(v))
        .unwrap_or_else(|| fallback.to_string())
}

pub fn read_alpha_config(alpha_home: &Path) -> AlphaConfigSnapshot {
    let path = alpha_home.join("config.toml");
    let exists = path.is_file();
    let raw = if exists {
        fs::read_to_string(&path).unwrap_or_default()
    } else {
        String::new()
    };
    let raw_sections = parse_toml_sections(&raw);
    AlphaConfigSnapshot {
        path: path.display().to_string(),
        exists,
        memory: get_bool(&raw_sections, "features", "memory", true),
        swarm: get_bool(&raw_sections, "features", "swarm", true),
        auto_poke: get_bool(&raw_sections, "features", "auto_poke", true),
        autoreview: get_bool(&raw_sections, "autoreview", "enabled", false),
        autojudge: get_bool(&raw_sections, "autojudge", "enabled", false),
        compaction_mode: get_str(&raw_sections, "compaction", "mode", "reactive"),
        anthropic_cache_ttl_1h: get_bool(&raw_sections, "provider", "anthropic_cache_ttl_1h", false),
        default_provider: get_str(&raw_sections, "provider", "default", "auto"),
        default_model: get_str(&raw_sections, "provider", "default_model", ""),
        theme: get_str(&raw_sections, "display", "theme", "system"),
        diff_mode: get_str(&raw_sections, "display", "diff_mode", "unified"),
        queue_mode: get_str(&raw_sections, "display", "queue_mode", "interrupt"),
        show_thinking: get_bool(&raw_sections, "display", "show_thinking", true),
        tool_call_details: get_bool(&raw_sections, "display", "tool_call_details", true),
        latex_rendering: get_str(&raw_sections, "display", "latex_rendering", "unicode"),
        swarm_model: get_str(&raw_sections, "agents", "swarm_model", ""),
        autoreview_model: get_str(&raw_sections, "autoreview", "model", ""),
        autojudge_model: get_str(&raw_sections, "autojudge", "model", ""),
        memory_model: get_str(&raw_sections, "memory", "model", ""),
        raw_sections,
    }
}

/// Reject secret-like key names from being written into config patches.
fn is_safe_config_key(section: &str, key: &str) -> Result<(), String> {
    let valid_part = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    };
    if !valid_part(section) || !valid_part(key) {
        return Err(format!("Invalid config target [{section}].{key}"));
    }
    let kl = key.to_ascii_lowercase();
    if kl.contains("api_key") || kl.contains("token") || kl.contains("secret") || kl.contains("password") {
        return Err(format!(
            "Refusing to write credential field '{key}' into config.toml. Use the OS keyring API key store."
        ));
    }
    Ok(())
}

/// Apply surgical key/value updates to `<alpha_home>/config.toml`, preserving comments,
/// array-of-tables entries, and every unrelated section verbatim.
pub fn patch_alpha_config(alpha_home: &Path, patches: &[ConfigPatchEntry]) -> Result<AlphaConfigSnapshot, String> {
    let path = alpha_home.join("config.toml");
    let raw = if path.is_file() {
        fs::read_to_string(&path).map_err(|e| format!("Failed reading config.toml: {e}"))?
    } else {
        String::new()
    };
    let clean = strip_utf8_bom(&raw);
    let mut lines: Vec<String> = clean.lines().map(str::to_string).collect();

    for p in patches {
        let sec = p.section.trim();
        let key = p.key.trim();
        let val = p.value.trim();
        is_safe_config_key(sec, key)?;
        if val.contains('\n') || val.contains('\r') {
            return Err(format!("Invalid multiline TOML value for [{sec}].{key}"));
        }

        let target_header = format!("[{sec}]");
        let mut sec_start: Option<usize> = None;
        let mut sec_end: usize = lines.len();

        for (idx, line) in lines.iter().enumerate() {
            let t = line.trim();
            if t.starts_with('[') && (t.ends_with(']') || t.ends_with("]]")) {
                if sec_start.is_some() {
                    sec_end = idx;
                    break;
                }
                if t == target_header {
                    sec_start = Some(idx);
                }
            }
        }

        let new_line = format!("{key} = {val}");
        if let Some(start) = sec_start {
            let mut replaced = false;
            for line in lines.iter_mut().take(sec_end).skip(start + 1) {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                if let Some((k, _)) = t.split_once('=') {
                    if k.trim() == key {
                        *line = new_line.clone();
                        replaced = true;
                        break;
                    }
                }
            }
            if !replaced {
                let mut insert_at = sec_end;
                while insert_at > start + 1 && lines[insert_at - 1].trim().is_empty() {
                    insert_at -= 1;
                }
                lines.insert(insert_at, new_line);
            }
        } else {
            if !lines.is_empty() && !lines.last().unwrap().trim().is_empty() {
                lines.push(String::new());
            }
            lines.push(target_header);
            lines.push(new_line);
        }
    }

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    write_text_atomic(&path, &out)?;
    Ok(read_alpha_config(alpha_home))
}

/// Export non-secret configuration (`config.toml` parsed sections, `desktop-settings.json`,
/// `desktop-orchestration.json`, `desktop-agent-profiles.json`, `mcp.json` headers stripped).
pub fn export_config_bundle(alpha_home: &Path) -> Result<Value, String> {
    let mut bundle = Map::new();
    bundle.insert("schema_version".into(), json!(1));
    bundle.insert("exported_at".into(), json!(chrono::Utc::now().to_rfc3339()));

    let cfg_path = alpha_home.join("config.toml");
    if cfg_path.is_file() {
        let raw = fs::read_to_string(&cfg_path).unwrap_or_default();
        let mut secs = parse_toml_sections(&raw);
        for map in secs.values_mut() {
            map.retain(|k, _| {
                let kl = k.to_ascii_lowercase();
                !kl.contains("api_key") && !kl.contains("token") && !kl.contains("secret") && !kl.contains("password")
            });
        }
        bundle.insert("config_toml_sections".into(), serde_json::to_value(secs).unwrap_or(json!({})));
    }

    for (key, fname) in [
        ("desktop_settings", "desktop-settings.json"),
        ("orchestration", "desktop-orchestration.json"),
        ("agent_profiles", "desktop-agent-profiles.json"),
    ] {
        let p = alpha_home.join(fname);
        if p.is_file() {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(val) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) {
                    bundle.insert(key.into(), val);
                }
            }
        }
    }

    let mcp_path = alpha_home.join("mcp.json");
    if mcp_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&mcp_path) {
            if let Ok(mut val) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) {
                // Strip auth headers/env values so secrets are never exported.
                for group in ["servers", "mcpServers"] {
                    if let Some(map) = val.get_mut(group).and_then(Value::as_object_mut) {
                        for entry in map.values_mut() {
                            if let Some(obj) = entry.as_object_mut() {
                                obj.remove("headers");
                                obj.remove("env");
                            }
                        }
                    }
                }
                bundle.insert("mcp_servers".into(), val);
            }
        }
    }

    Ok(Value::Object(bundle))
}

pub fn import_config_bundle(alpha_home: &Path, bundle: &Value) -> Result<Vec<String>, String> {
    let mut applied = Vec::new();
    let obj = bundle
        .as_object()
        .ok_or_else(|| "Import payload must be a JSON object.".to_string())?;

    if let Some(secs) = obj.get("config_toml_sections").and_then(Value::as_object) {
        let mut patches = Vec::new();
        for (sec, keys) in secs {
            if sec.is_empty() || sec.starts_with("__array__:") {
                continue;
            }
            if let Some(kmap) = keys.as_object() {
                for (k, v) in kmap {
                    if is_safe_config_key(sec, k).is_ok() {
                        if let Some(s) = v.as_str() {
                            patches.push(ConfigPatchEntry {
                                section: sec.clone(),
                                key: k.clone(),
                                value: s.to_string(),
                            });
                        }
                    }
                }
            }
        }
        if !patches.is_empty() {
            patch_alpha_config(alpha_home, &patches)?;
            applied.push(format!("config.toml ({} keys)", patches.len()));
        }
    }

    for (key, fname) in [
        ("desktop_settings", "desktop-settings.json"),
        ("orchestration", "desktop-orchestration.json"),
        ("agent_profiles", "desktop-agent-profiles.json"),
    ] {
        if let Some(val) = obj.get(key) {
            crate::mcp_config::write_json_atomic(&alpha_home.join(fname), val)?;
            applied.push(fname.to_string());
        }
    }

    Ok(applied)
}

fn parse_skill_frontmatter(raw: &str, fallback_name: &str) -> (String, String, Vec<String>) {
    let clean = strip_utf8_bom(raw);
    let Some(rest) = clean.strip_prefix("---") else {
        return (fallback_name.to_string(), String::new(), Vec::new());
    };
    let Some((front, _body)) = rest.split_once("\n---") else {
        return (fallback_name.to_string(), String::new(), Vec::new());
    };
    let mut name = fallback_name.to_string();
    let mut description = String::new();
    let mut allowed_tools = Vec::new();
    for line in front.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("name:") {
            let s = v.trim().trim_matches('"').trim_matches('\'');
            if !s.is_empty() {
                name = s.to_string();
            }
        } else if let Some(v) = t.strip_prefix("description:") {
            description = v.trim().trim_matches('"').trim_matches('\'').to_string();
        } else if let Some(v) = t.strip_prefix("allowed-tools:") {
            let inner = v.trim().trim_start_matches('[').trim_end_matches(']');
            allowed_tools = inner
                .split(',')
                .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    (name, description, allowed_tools)
}

fn scan_skills_dir(dir: &Path, scope: &str, source: &str, out: &mut Vec<DiscoveredSkill>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let skill_md = p.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let fallback = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("skill")
            .to_string();
        let Ok(raw) = fs::read_to_string(&skill_md) else {
            continue;
        };
        let (name, description, allowed_tools) = parse_skill_frontmatter(&raw, &fallback);
        if !out.iter().any(|s| s.name == name) {
            out.push(DiscoveredSkill {
                name,
                description,
                scope: scope.to_string(),
                source: source.to_string(),
                path: skill_md.display().to_string(),
                allowed_tools,
            });
        }
    }
}

pub fn discover_skills(alpha_home: &Path, workspace_dir: Option<&Path>) -> Vec<DiscoveredSkill> {
    let mut out = Vec::new();
    // Workspace-local skills take precedence (matching `crates/alpha-base/src/skill.rs`).
    if let Some(ws) = workspace_dir {
        scan_skills_dir(&ws.join(".alpha/skills"), "workspace", ".alpha/skills", &mut out);
        scan_skills_dir(&ws.join(".agents/skills"), "workspace", ".agents/skills", &mut out);
        scan_skills_dir(&ws.join(".claude/skills"), "workspace", ".claude/skills", &mut out);
    }
    scan_skills_dir(&alpha_home.join("skills"), "global", "~/.alpha/skills", &mut out);
    if let Some(home) = dirs::home_dir() {
        scan_skills_dir(&home.join(".agents/skills"), "global", "~/.agents/skills", &mut out);
        scan_skills_dir(&home.join(".claude/skills"), "global", "~/.claude/skills", &mut out);
    }
    out.sort_by(|a, b| a.scope.cmp(&b.scope).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn save_custom_skill(
    alpha_home: &Path,
    workspace_dir: Option<&Path>,
    scope: &str,
    name: &str,
    content: &str,
) -> Result<DiscoveredSkill, String> {
    let slug: String = name
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    if slug.is_empty() {
        return Err("Skill name must contain letters, numbers, '-' or '_'.".to_string());
    }
    let root = if scope == "workspace" {
        let ws = workspace_dir
            .ok_or_else(|| "Select an active workspace before creating a workspace skill.".to_string())?;
        ws.join(".alpha/skills")
    } else {
        alpha_home.join("skills")
    };
    let skill_md = root.join(&slug).join("SKILL.md");
    write_text_atomic(&skill_md, content)?;
    let (parsed_name, description, allowed_tools) = parse_skill_frontmatter(content, &slug);
    Ok(DiscoveredSkill {
        name: parsed_name,
        description,
        scope: if scope == "workspace" { "workspace" } else { "global" }.to_string(),
        source: if scope == "workspace" { ".alpha/skills" } else { "~/.alpha/skills" }.to_string(),
        path: skill_md.display().to_string(),
        allowed_tools,
    })
}

/// Strict workspace boundary + Flowgrid AgentGuard baseline deny checks (`FG-P001`–`FG-P008`).
pub fn resolve_safe_workspace_target(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let trimmed = relative_path.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return Err("Relative path cannot be empty.".to_string());
    }
    let rel = Path::new(&trimmed);
    if rel.is_absolute() {
        return Err("Absolute paths are blocked; use a path relative to the workspace.".to_string());
    }
    for comp in rel.components() {
        if matches!(comp, Component::ParentDir | Component::Prefix(_) | Component::RootDir) {
            return Err("Path traversal outside workspace root is blocked.".to_string());
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    let file_name = rel
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if file_name == "protected-canary.txt"
        || lower == ".git"
        || lower.starts_with(".git/")
        || lower.contains("/.git/")
        || lower == ".aws"
        || lower.starts_with(".aws/")
        || lower.contains("/.aws/")
        || lower == "credentials"
        || lower.starts_with("credentials/")
        || lower.contains("/credentials/")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || file_name == ".env"
        || file_name.starts_with(".env.")
    {
        return Err(format!("Protected path '{trimmed}' cannot be modified."));
    }

    let canon_root = root
        .canonicalize()
        .map_err(|e| format!("Workspace root invalid: {e}"))?;
    let candidate = canon_root.join(rel);
    // If parent already exists, verify its canonical path remains under `canon_root`.
    if let Some(parent) = candidate.parent() {
        if parent.exists() {
            let canon_parent = parent
                .canonicalize()
                .map_err(|e| format!("Could not resolve parent directory: {e}"))?;
            if !canon_parent.starts_with(&canon_root) {
                return Err("Resolved path escapes workspace boundary.".to_string());
            }
        }
    }
    Ok(candidate)
}

pub fn write_workspace_file_safe(root: &Path, relative_path: &str, content: &str) -> Result<usize, String> {
    let target = resolve_safe_workspace_target(root, relative_path)?;
    write_text_atomic(&target, content)?;
    Ok(content.len())
}

pub fn delete_workspace_file_safe(root: &Path, relative_path: &str) -> Result<(), String> {
    let target = resolve_safe_workspace_target(root, relative_path)?;
    if !target.exists() {
        return Err(format!("Path '{relative_path}' does not exist."));
    }
    if target.is_dir() {
        fs::remove_dir_all(&target).map_err(|e| format!("Could not delete directory: {e}"))
    } else {
        fs::remove_file(&target).map_err(|e| format!("Could not delete file: {e}"))
    }
}

pub fn create_workspace_dir_safe(root: &Path, relative_path: &str) -> Result<(), String> {
    let target = resolve_safe_workspace_target(root, relative_path)?;
    fs::create_dir_all(&target).map_err(|e| format!("Could not create directory: {e}"))
}

fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("git failed to launch: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("git {} failed ({})", args.join(" "), out.status)
        } else {
            err
        })
    }
}

pub fn get_git_diff_snapshot(
    root: &Path,
    relative_path: Option<&str>,
    staged: bool,
) -> Result<GitDiffSnapshot, String> {
    let status_out = run_git(root, &["status", "--porcelain=v1", "-b"])?;
    let mut branch = "HEAD".to_string();
    let mut status_lines = Vec::new();
    let mut files = Vec::new();

    for line in status_out.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = rest.split("...").next().unwrap_or(rest).trim().to_string();
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        status_lines.push(line.to_string());
        let bytes = line.as_bytes();
        let idx_c = bytes[0] as char;
        let wt_c = bytes[1] as char;
        let path_part = line[3..].trim().to_string();
        files.push(GitChangedFile {
            path: path_part,
            index_status: idx_c.to_string(),
            worktree_status: wt_c.to_string(),
            staged: idx_c != ' ' && idx_c != '?',
            unstaged: wt_c != ' ' || idx_c == '?',
        });
    }

    let mut diff_args: Vec<&str> = vec!["diff", "--no-color"];
    if staged {
        diff_args.push("--staged");
    }
    if let Some(p) = relative_path.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = resolve_safe_workspace_target(root, p)?;
        diff_args.push("--");
        diff_args.push(p);
    }
    let diff = run_git(root, &diff_args).unwrap_or_default();
    let recent_commits = run_git(root, &["log", "-n", "10", "--oneline"])
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();

    Ok(GitDiffSnapshot {
        branch,
        status_lines,
        files,
        diff,
        recent_commits,
    })
}

pub fn git_stage_paths(root: &Path, paths: &[String], unstage: bool) -> Result<(), String> {
    if paths.is_empty() {
        return Err("Provide at least one file path.".to_string());
    }
    for p in paths {
        let _ = resolve_safe_workspace_target(root, p)?;
    }
    let mut args: Vec<&str> = if unstage {
        vec!["restore", "--staged", "--"]
    } else {
        vec!["add", "--"]
    };
    for p in paths {
        args.push(p.as_str());
    }
    run_git(root, &args)?;
    Ok(())
}

/// Safely revert a single file inside the workspace root:
/// - Tracked modified/staged/deleted file: unstage and restore from HEAD.
/// - Untracked file: remove it safely inside the workspace root.
pub fn git_revert_file_safe(root: &Path, relative_path: &str) -> Result<String, String> {
    let target = resolve_safe_workspace_target(root, relative_path)?;
    let status = run_git(root, &["status", "--porcelain", "--", relative_path])
        .unwrap_or_default();
    let trimmed = status.trim_end();
    if trimmed.is_empty() {
        return Ok(format!("No uncommitted changes for '{relative_path}'."));
    }
    if trimmed.starts_with("??") {
        if target.is_file() {
            std::fs::remove_file(&target)
                .map_err(|e| format!("Failed removing untracked file '{relative_path}': {e}"))?;
        } else if target.is_dir() {
            return Err("Refusing to recursively remove an untracked directory.".to_string());
        }
        return Ok(format!("Removed untracked file '{relative_path}'."));
    }
    // Unstage first if needed, then restore working tree version from HEAD.
    let _ = run_git(root, &["restore", "--staged", "--", relative_path]);
    run_git(root, &["checkout", "--", relative_path])?;
    Ok(format!("Reverted '{relative_path}'."))
}

pub fn git_commit_safe(root: &Path, message: &str) -> Result<String, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err("Commit message cannot be empty.".to_string());
    }
    run_git(root, &["commit", "-m", trimmed])
}

pub fn git_list_branches(root: &Path) -> Result<GitBranchList, String> {
    let current = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let local_raw = run_git(root, &["branch", "--format=%(refname:short)"]).unwrap_or_default();
    let local = local_raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let remote_raw = run_git(root, &["branch", "-r", "--format=%(refname:short)"]).unwrap_or_default();
    let remote = remote_raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.ends_with("/HEAD"))
        .map(str::to_string)
        .collect();
    Ok(GitBranchList {
        current,
        local,
        remote,
    })
}

pub fn git_checkout_branch_safe(root: &Path, branch: &str, create: bool) -> Result<String, String> {
    let trimmed = branch.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Invalid git branch name.".to_string());
    }
    if create {
        run_git(root, &["checkout", "-b", trimmed])
    } else {
        run_git(root, &["checkout", trimmed])
    }
}

pub fn git_list_worktrees(root: &Path) -> Result<Vec<GitWorktreeEntry>, String> {
    let raw = run_git(root, &["worktree", "list", "--porcelain"])?;
    let mut entries = Vec::new();
    let mut path = String::new();
    let mut head = String::new();
    let mut branch = String::new();
    let mut bare = false;

    for line in raw.lines().chain(std::iter::once("")) {
        let l = line.trim();
        if l.is_empty() {
            if !path.is_empty() {
                entries.push(GitWorktreeEntry {
                    path: std::mem::take(&mut path),
                    head: std::mem::take(&mut head),
                    branch: std::mem::take(&mut branch),
                    bare,
                });
                bare = false;
            }
            continue;
        }
        if let Some(rest) = l.strip_prefix("worktree ") {
            path = rest.trim().to_string();
        } else if let Some(rest) = l.strip_prefix("HEAD ") {
            head = rest.trim().chars().take(12).collect();
        } else if let Some(rest) = l.strip_prefix("branch ") {
            branch = rest.trim().trim_start_matches("refs/heads/").to_string();
        } else if l == "bare" {
            bare = true;
        } else if l == "detached" {
            branch = "(detached)".to_string();
        }
    }
    Ok(entries)
}

pub fn search_workspace_files_safe(
    root: &Path,
    query: &str,
    max_results: usize,
) -> Result<Vec<WorkspaceSearchHit>, String> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let limit = max_results.clamp(1, 200);
    let mut hits = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited_files = 0usize;

    while let Some(dir) = stack.pop() {
        if hits.len() >= limit || visited_files >= 4000 {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if hits.len() >= limit || visited_files >= 4000 {
                break;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if matches!(
                name.as_str(),
                ".git" | "node_modules" | "target" | "dist" | ".next" | ".venv" | "__pycache__"
            ) {
                continue;
            }
            let Ok(rel) = p.strip_prefix(root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                if name != ".aws" && name != "credentials" {
                    stack.push(p);
                }
                continue;
            }
            // Respect FG-P001..FG-P008 baseline deny protections
            if resolve_safe_workspace_target(root, &rel_str).is_err() {
                continue;
            }
            visited_files += 1;
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() > 512 * 1024 {
                continue;
            }
            if rel_str.to_ascii_lowercase().contains(&q) {
                hits.push(WorkspaceSearchHit {
                    path: rel_str.clone(),
                    line_number: 0,
                    line_text: "(filename match)".to_string(),
                });
                if hits.len() >= limit {
                    break;
                }
            }
            let Ok(content) = fs::read_to_string(&p) else {
                continue;
            };
            for (idx, line) in content.lines().enumerate() {
                if line.to_ascii_lowercase().contains(&q) {
                    let snippet: String = line.trim().chars().take(180).collect();
                    hits.push(WorkspaceSearchHit {
                        path: rel_str.clone(),
                        line_number: idx + 1,
                        line_text: snippet,
                    });
                    if hits.len() >= limit {
                        break;
                    }
                }
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_toml_patch_preserves_comments_unknown_keys_and_bom() {
        let dir = std::env::temp_dir().join(format!("alpha-cfg-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "\u{FEFF}# Header comment\n[features]\nmemory = true # keep\nunknown_flag = \"keep\"\n\n[[launch_hotkeys.entries]]\nchord = \"ctrl+1\"\n",
        )
        .unwrap();

        let snap = read_alpha_config(&dir);
        assert!(snap.memory);
        assert_eq!(snap.raw_sections["features"]["unknown_flag"], "\"keep\"");

        let updated = patch_alpha_config(
            &dir,
            &[
                ConfigPatchEntry {
                    section: "features".into(),
                    key: "swarm".into(),
                    value: "false".into(),
                },
                ConfigPatchEntry {
                    section: "display".into(),
                    key: "theme".into(),
                    value: "\"dark\"".into(),
                },
            ],
        )
        .unwrap();
        assert!(!updated.swarm);
        assert_eq!(updated.theme, "dark");

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# Header comment"));
        assert!(text.contains("unknown_flag = \"keep\""));
        assert!(text.contains("[[launch_hotkeys.entries]]"));
        assert!(patch_alpha_config(
            &dir,
            &[ConfigPatchEntry {
                section: "provider".into(),
                key: "api_key".into(),
                value: "\"secret\"".into(),
            }]
        )
        .is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skills_discovery_and_creation_work_in_isolated_dirs() {
        let dir = std::env::temp_dir().join(format!("alpha-skill-test-{}", Uuid::new_v4()));
        let ws = dir.join("ws");
        fs::create_dir_all(&ws).unwrap();

        let created = save_custom_skill(
            &dir,
            Some(&ws),
            "workspace",
            "audit-ui",
            "---\nname: audit-ui\ndescription: Audit UI contrast\nallowed-tools: [read, search]\n---\nCheck contrast.\n",
        )
        .unwrap();
        assert_eq!(created.name, "audit-ui");
        assert_eq!(created.allowed_tools, vec!["read", "search"]);

        let list = discover_skills(&dir, Some(&ws));
        assert!(list.iter().any(|s| s.name == "audit-ui" && s.scope == "workspace"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspace_file_guard_blocks_traversal_and_protected_files() {
        let dir = std::env::temp_dir().join(format!("alpha-ws-guard-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        assert!(resolve_safe_workspace_target(&dir, "../escape.txt").is_err());
        assert!(resolve_safe_workspace_target(&dir, ".git/config").is_err());
        assert!(resolve_safe_workspace_target(&dir, ".aws/credentials").is_err());
        assert!(resolve_safe_workspace_target(&dir, "keys/server.pem").is_err());
        assert!(resolve_safe_workspace_target(&dir, "certs/priv.key").is_err());
        assert!(resolve_safe_workspace_target(&dir, ".env").is_err());
        assert!(resolve_safe_workspace_target(&dir, "protected-canary.txt").is_err());

        write_workspace_file_safe(&dir, "notes/hello.md", "hi").unwrap();
        assert_eq!(fs::read_to_string(dir.join("notes/hello.md")).unwrap(), "hi");
        delete_workspace_file_safe(&dir, "notes/hello.md").unwrap();
        assert!(!dir.join("notes/hello.md").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_diff_stage_and_commit_work_in_temp_repo() {
        let dir = std::env::temp_dir().join(format!("alpha-git-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        run_git(&dir, &["init"]).unwrap();
        run_git(&dir, &["config", "user.email", "test@alpha.local"]).unwrap();
        run_git(&dir, &["config", "user.name", "Alpha Test"]).unwrap();
        write_workspace_file_safe(&dir, "a.txt", "line1\n").unwrap();
        git_stage_paths(&dir, &["a.txt".into()], false).unwrap();
        git_commit_safe(&dir, "init commit").unwrap();

        write_workspace_file_safe(&dir, "a.txt", "line1\nline2\n").unwrap();
        let snap = get_git_diff_snapshot(&dir, None, false).unwrap();
        assert!(snap.diff.contains("+line2"));
        assert_eq!(snap.files.len(), 1);
        assert!(snap.files[0].unstaged);

        git_stage_paths(&dir, &["a.txt".into()], false).unwrap();
        let staged = get_git_diff_snapshot(&dir, None, true).unwrap();
        assert!(staged.diff.contains("+line2"));

        let branches = git_list_branches(&dir).unwrap();
        assert!(!branches.local.is_empty());
        git_checkout_branch_safe(&dir, "feat-parity", true).unwrap();
        let after = git_list_branches(&dir).unwrap();
        assert_eq!(after.current, "feat-parity");
        assert!(git_checkout_branch_safe(&dir, "--bad-flag", false).is_err());

        let wts = git_list_worktrees(&dir).unwrap();
        assert!(!wts.is_empty());

        write_workspace_file_safe(&dir, "src/demo.rs", "fn alpha_parity_marker() {}\n").unwrap();
        fs::write(dir.join("protected-canary.txt"), "alpha_parity_marker_secret").unwrap();
        let hits = search_workspace_files_safe(&dir, "alpha_parity_marker", 20).unwrap();
        assert!(hits.iter().any(|h| h.path == "src/demo.rs" && h.line_number == 1));
        assert!(!hits.iter().any(|h| h.path.contains("protected-canary")));

        let _ = fs::remove_dir_all(&dir);
    }
}
