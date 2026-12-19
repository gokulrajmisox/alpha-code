use crate::types::{
    ArtifactChecksum, ProductRoadmap, ProjectDiscoveryReport, ReleaseReadinessReport,
    RoadmapItemStatus,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

/// Evaluate release readiness strictly from actual repository artifacts and completed roadmap gates.
/// `requires_human_approval` is ALWAYS `true` — ALPHA CODE never auto-publishes.
pub fn evaluate_release_readiness(
    disc: &ProjectDiscoveryReport,
    roadmap: &ProductRoadmap,
    artifact_paths: &[&Path],
    signing_configured: bool,
) -> ReleaseReadinessReport {
    let manifest_present = !disc.manifests.is_empty();
    let license_present = !disc.license_files.is_empty();
    let changelog_present = disc
        .doc_files
        .iter()
        .any(|d| d.to_ascii_lowercase().contains("changelog"));
    let readme_present = disc
        .doc_files
        .iter()
        .any(|d| d.to_ascii_lowercase().ends_with("readme.md"));
    let ci_present = !disc.ci_and_deploy_files.is_empty();
    let build_scripts_present = !disc.build_scripts.is_empty();
    let test_scripts_present = !disc.test_scripts.is_empty();

    let total_features = roadmap.items.len();
    let completed_features = roadmap
        .items
        .iter()
        .filter(|i| i.status == RoadmapItemStatus::Completed)
        .count();

    let mut checksums = Vec::new();
    for p in artifact_paths {
        if let Ok(bytes) = fs::read(p) {
            let mut h = Sha256::new();
            h.update(&bytes);
            checksums.push(ArtifactChecksum {
                path: p.to_string_lossy().to_string(),
                sha256: hex::encode(h.finalize()),
                size_bytes: bytes.len() as u64,
            });
        }
    }

    let mut blockers = Vec::new();
    if !manifest_present {
        blockers.push("Missing build/package manifest.".to_string());
    }
    if !build_scripts_present {
        blockers.push("No build command/script detected.".to_string());
    }
    if !test_scripts_present {
        blockers.push("No automated test command/script detected.".to_string());
    }
    if !license_present {
        blockers.push("Missing LICENSE file.".to_string());
    }
    if !readme_present {
        blockers.push("Missing README.md.".to_string());
    }
    if !signing_configured {
        blockers.push("Code-signing credentials/certificate not configured.".to_string());
    }
    if total_features > 0 && completed_features < total_features {
        blockers.push(format!(
            "{} of {} roadmap items have not passed all quality gates.",
            total_features - completed_features,
            total_features
        ));
    }

    let ready_for_human_signoff = blockers.is_empty();

    ReleaseReadinessReport {
        version_detected: disc.detected_version.clone(),
        build_scripts_present,
        test_scripts_present,
        manifest_present,
        license_present,
        changelog_present,
        readme_present,
        ci_present,
        signing_ready: signing_configured,
        checksums,
        blockers,
        completed_features,
        total_features,
        requires_human_approval: true,
        ready_for_human_signoff,
    }
}
