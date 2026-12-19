use crate::types::{DebtMarker, IntakeMode, ProjectDiscoveryReport};
use alpha_memory::discover_repository;
use anyhow::Result;
use chrono::Utc;
use std::fs;
use std::path::Path;

pub fn discover_project(
    project_id: &str,
    root: &Path,
    intake_mode: IntakeMode,
) -> Result<ProjectDiscoveryReport> {
    let (repo_disc, rel_files) = discover_repository(root, &[], 512 * 1024, 4_000)?;
    let canonical = Path::new(&repo_disc.root_path);

    let mut backend_indicators = Vec::new();
    let mut frontend_indicators = Vec::new();
    let mut auth_files = Vec::new();
    let mut ci_and_deploy_files = Vec::new();
    let mut license_files = Vec::new();
    let mut build_scripts = Vec::new();
    let mut test_scripts = Vec::new();
    let mut detected_version: Option<String> = None;
    let mut debt_markers = Vec::new();

    for rel in &rel_files {
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let lower = rel_str.to_ascii_lowercase();
        let fname = rel
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_ascii_lowercase())
            .unwrap_or_default();

        if lower.contains("src-tauri") || lower.contains("crates/") || lower.contains("server/") || lower.ends_with(".rs") || lower.ends_with(".py") || lower.ends_with(".go") {
            if backend_indicators.len() < 16 {
                backend_indicators.push(rel_str.clone());
            }
        }
        if lower.ends_with(".tsx") || lower.ends_with(".jsx") || lower.ends_with(".css") || lower.ends_with(".html") {
            if frontend_indicators.len() < 16 {
                frontend_indicators.push(rel_str.clone());
            }
        }
        if lower.contains("auth") || lower.contains("oauth") || lower.contains("login") || lower.contains("secret") || lower.contains("keyring") {
            auth_files.push(rel_str.clone());
        }
        if lower.contains(".github/workflows") || fname == "dockerfile" || fname.contains("docker-compose") || fname == "tauri.conf.json" || lower.contains("packaging/") {
            ci_and_deploy_files.push(rel_str.clone());
        }
        if fname.starts_with("license") || fname == "notice" {
            license_files.push(rel_str.clone());
        }

        // Read actual manifest files instead of guessing from filenames.
        let full = canonical.join(rel);
        if fname == "cargo.toml" {
            if let Ok(raw) = fs::read_to_string(&full) {
                if detected_version.is_none() {
                    detected_version = extract_toml_version(&raw);
                }
                if !build_scripts.iter().any(|s| s == "cargo build") {
                    build_scripts.push("cargo build".to_string());
                }
                if !test_scripts.iter().any(|s| s == "cargo test") {
                    test_scripts.push("cargo test".to_string());
                }
            }
        } else if fname == "package.json" {
            if let Ok(raw) = fs::read_to_string(&full) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if detected_version.is_none() {
                        detected_version = val.get("version").and_then(serde_json::Value::as_str).map(str::to_string);
                    }
                    if let Some(scripts) = val.get("scripts").and_then(serde_json::Value::as_object) {
                        for (k, v) in scripts {
                            let entry = format!("npm run {k} ({})", v.as_str().unwrap_or(""));
                            if k.contains("build") || k.contains("typecheck") {
                                build_scripts.push(entry);
                            } else if k.contains("test") {
                                test_scripts.push(entry);
                            }
                        }
                    }
                }
            }
        } else if debt_markers.len() < 80
            && matches!(
                rel.extension().and_then(|e| e.to_str()).unwrap_or(""),
                "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go"
            )
        {
            if let Ok(raw) = fs::read_to_string(&full) {
                for (i, line) in raw.lines().enumerate() {
                    if debt_markers.len() >= 80 {
                        break;
                    }
                    let marker = if line.contains("TODO") {
                        Some("TODO")
                    } else if line.contains("FIXME") {
                        Some("FIXME")
                    } else if line.contains("unimplemented!(") || line.contains("todo!(") {
                        Some("UNIMPLEMENTED")
                    } else {
                        None
                    };
                    if let Some(m) = marker {
                        debt_markers.push(DebtMarker {
                            path: rel_str.clone(),
                            line: i + 1,
                            marker: m.to_string(),
                            text: line.trim().chars().take(120).collect(),
                        });
                    }
                }
            }
        }
    }

    let mut exists_summary = Vec::new();
    let mut incomplete_summary = Vec::new();
    let mut missing_summary = Vec::new();

    if !repo_disc.manifests.is_empty() {
        exists_summary.push(format!("{} project manifest(s) detected ({}).", repo_disc.manifests.len(), repo_disc.manifests.iter().take(4).cloned().collect::<Vec<_>>().join(", ")));
    } else {
        missing_summary.push("No build/package manifest detected (Cargo.toml, package.json, pyproject.toml, go.mod).".to_string());
    }
    if !repo_disc.entry_points.is_empty() {
        exists_summary.push(format!("{} application entry point(s) discovered.", repo_disc.entry_points.len()));
    }
    if !repo_disc.test_files.is_empty() {
        exists_summary.push(format!("{} test file(s) discovered.", repo_disc.test_files.len()));
    } else {
        missing_summary.push("No automated test files detected.".to_string());
    }
    if !repo_disc.doc_files.is_empty() {
        exists_summary.push(format!("{} markdown documentation file(s) discovered.", repo_disc.doc_files.len()));
    } else {
        missing_summary.push("No markdown documentation / README detected.".to_string());
    }
    if !ci_and_deploy_files.is_empty() {
        exists_summary.push(format!("{} CI/packaging/deploy file(s) discovered.", ci_and_deploy_files.len()));
    } else {
        missing_summary.push("No CI workflow, Dockerfile, or packaging configuration detected.".to_string());
    }
    if license_files.is_empty() {
        missing_summary.push("No LICENSE file detected at repository root or scanned paths.".to_string());
    } else {
        exists_summary.push(format!("License/notice files present ({}).", license_files.join(", ")));
    }
    if !auth_files.is_empty() {
        exists_summary.push(format!("{} auth/security-related source file(s) found.", auth_files.len()));
    }
    if !debt_markers.is_empty() {
        incomplete_summary.push(format!(
            "{} explicit TODO/FIXME/unimplemented marker(s) found in source files.",
            debt_markers.len()
        ));
    }
    if test_scripts.is_empty() {
        incomplete_summary.push("No explicit test script found in package.json or Cargo manifest checks.".to_string());
    }

    Ok(ProjectDiscoveryReport {
        project_id: project_id.to_string(),
        project_name: repo_disc.project_name,
        root_path: repo_disc.root_path,
        intake_mode,
        repo_revision: repo_disc.repo_revision,
        detected_version,
        languages: repo_disc.languages,
        frameworks: repo_disc.frameworks,
        manifests: repo_disc.manifests,
        entry_points: repo_disc.entry_points,
        backend_indicators,
        frontend_indicators,
        api_files: repo_disc.api_files,
        schema_files: repo_disc.schema_files,
        auth_files,
        test_files: repo_disc.test_files,
        doc_files: repo_disc.doc_files,
        config_files: repo_disc.config_files,
        ci_and_deploy_files,
        license_files,
        build_scripts,
        test_scripts,
        source_file_count: repo_disc.source_file_count,
        excluded_file_count: repo_disc.excluded_file_count,
        debt_markers,
        exists_summary,
        incomplete_summary,
        missing_summary,
        discovered_at: Utc::now().to_rfc3339(),
    })
}

fn extract_toml_version(raw: &str) -> Option<String> {
    let mut in_pkg = false;
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[package]";
            continue;
        }
        if in_pkg {
            if let Some(rest) = t.strip_prefix("version") {
                let rhs = rest.trim().strip_prefix('=')?;
                let ver = rhs.trim().trim_matches(|c| c == '"' || c == '\'');
                if !ver.is_empty() {
                    return Some(ver.to_string());
                }
            }
        }
    }
    None
}
