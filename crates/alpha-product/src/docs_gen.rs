use crate::types::{EvidenceSource, ProductWorkspaceState};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    Readme,
    Architecture,
    QuickStart,
    ApiReference,
    SecurityPolicy,
    ReleaseNotes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneratedDoc {
    pub kind: DocKind,
    pub filename: String,
    pub content: String,
    pub grounded_fact_count: usize,
    pub proposed_count: usize,
}

/// Generate grounded Markdown documentation drafts strictly from actual discovered state.
/// Never invents unsupported capabilities or drops existing license notices.
pub fn generate_documentation_draft(state: &ProductWorkspaceState, kind: DocKind) -> GeneratedDoc {
    let disc = &state.discovery;
    let ver = disc.detected_version.as_deref().unwrap_or("unversioned");
    let license_note = if disc.license_files.is_empty() {
        "No LICENSE file was detected during repository discovery; add or preserve an explicit license before distribution.".to_string()
    } else {
        format!("Existing license/notice files preserved: {}.", disc.license_files.join(", "))
    };

    let (filename, content, facts, proposed) = match kind {
        DocKind::Readme => (
            "README.draft.md".to_string(),
            format!(
                "# {name}\n\n\
Version detected: `{ver}`  \n\
Languages: {langs}  \n\
Frameworks: {fws}\n\n\
## Overview\n\n\
{purpose}\n\n\
## Discovered Entry Points\n\n{entries}\n\n\
## Build & Test Commands\n\n{cmds}\n\n\
## Project Status\n\n\
- Files scanned: {files}\n\
- Test files detected: {tests}\n\
- Open TODO/FIXME/unimplemented markers: {debt}\n\n\
## License\n\n{license_note}\n",
                name = disc.project_name,
                langs = disc.languages.join(", "),
                fws = if disc.frameworks.is_empty() { "none detected".to_string() } else { disc.frameworks.join(", ") },
                purpose = state.definition.purpose.statement,
                entries = bullet_or_none(&disc.entry_points),
                cmds = bullet_or_none(&disc.build_scripts.iter().chain(disc.test_scripts.iter()).cloned().collect::<Vec<_>>()),
                files = disc.source_file_count,
                tests = disc.test_files.len(),
                debt = disc.debt_markers.len(),
            ),
            2,
            1,
        ),
        DocKind::Architecture => {
            let mut fact_count = 0usize;
            let mut prop_count = 0usize;
            let mut lines = vec![format!("# {} — Architecture (Draft)", disc.project_name), String::new()];
            lines.push(format!("Overview: {}", state.architecture.system_overview.statement));
            lines.push(String::new());
            lines.push("## Components & Boundaries".to_string());
            for s in state.architecture.components.iter().chain(state.architecture.data_architecture.iter()).chain(state.architecture.api_design.iter()) {
                let tag = match &s.source {
                    EvidenceSource::RepositoryFact { path, .. } => {
                        fact_count += 1;
                        format!("fact: `{path}`")
                    }
                    EvidenceSource::ProposedImprovement { .. } => {
                        prop_count += 1;
                        "proposed".to_string()
                    }
                };
                lines.push(format!("- [{tag}] {}", s.statement));
            }
            lines.push(String::new());
            lines.push("## Security & Deployment".to_string());
            lines.push(format!("- Auth: {}", state.architecture.auth_design.statement));
            lines.push(format!("- Deployment: {}", state.architecture.deployment_architecture.statement));
            ("ARCHITECTURE.draft.md".to_string(), lines.join("\n"), fact_count, prop_count)
        }
        DocKind::QuickStart => (
            "QUICK_START.draft.md".to_string(),
            format!(
                "# Quick Start — {}\n\n## Prerequisites\n\nDetected languages: {}\n\n## Build\n\n{}\n\n## Test\n\n{}\n",
                disc.project_name,
                disc.languages.join(", "),
                bullet_or_none(&disc.build_scripts),
                bullet_or_none(&disc.test_scripts),
            ),
            disc.build_scripts.len() + disc.test_scripts.len(),
            0,
        ),
        DocKind::ApiReference => (
            "API_REFERENCE.draft.md".to_string(),
            format!(
                "# API / IPC Modules — {}\n\nDetected API/IPC/server modules:\n\n{}\n\n_Inspect each module directly for exact wire signatures; no endpoints are invented here._\n",
                disc.project_name,
                bullet_or_none(&disc.api_files),
            ),
            disc.api_files.len(),
            0,
        ),
        DocKind::SecurityPolicy => (
            "SECURITY.draft.md".to_string(),
            format!(
                "# Security Policy — {}\n\n## Discovered Security & Auth Files\n\n{}\n\n## Baseline Controls\n\n{}\n\n{}\n",
                disc.project_name,
                bullet_or_none(&disc.auth_files),
                state.definition.security_requirements.iter().map(|r| format!("- {}", r.statement)).collect::<Vec<_>>().join("\n"),
                license_note,
            ),
            disc.auth_files.len(),
            state.definition.security_requirements.len(),
        ),
        DocKind::ReleaseNotes => (
            "RELEASE_NOTES.draft.md".to_string(),
            format!(
                "# Release Notes Draft — {} ({})\n\n\
Human approval required before signing or publishing: `true`\n\n\
## Completed Roadmap Items\n\n{}\n\n\
## Open Release Blockers\n\n{}\n",
                disc.project_name,
                ver,
                bullet_or_none(
                    &state
                        .roadmap
                        .items
                        .iter()
                        .filter(|i| i.status == crate::types::RoadmapItemStatus::Completed)
                        .map(|i| i.title.clone())
                        .collect::<Vec<_>>()
                ),
                bullet_or_none(&state.release.blockers),
            ),
            state.release.completed_features,
            state.release.blockers.len(),
        ),
    };

    GeneratedDoc {
        kind,
        filename,
        content,
        grounded_fact_count: facts,
        proposed_count: proposed,
    }
}

fn bullet_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "- None detected.".to_string()
    } else {
        items.iter().map(|s| format!("- `{s}`")).collect::<Vec<_>>().join("\n")
    }
}
