use crate::types::{
    HealthMetric, ProductHealthDashboard, ProductRoadmap, ProjectDiscoveryReport,
    QualityGateKind, QualityGateState, ReleaseReadinessReport, RoadmapItemStatus,
};
use chrono::Utc;

fn metric(
    name: &str,
    numerator: usize,
    denominator: usize,
    formula: impl Into<String>,
) -> HealthMetric {
    let score_pct = if denominator == 0 {
        None
    } else {
        Some(((numerator as f32 / denominator as f32) * 100.0).clamp(0.0, 100.0))
    };
    let status = match score_pct {
        None => "unknown",
        Some(p) if p >= 80.0 => "healthy",
        Some(p) if p >= 50.0 => "partial",
        Some(_) => "attention",
    }
    .to_string();
    HealthMetric {
        name: name.to_string(),
        score_pct,
        numerator,
        denominator,
        formula_explanation: formula.into(),
        status,
    }
}

/// Calculate transparent product health metrics strictly from actual discovered artifacts,
/// roadmap state, quality gates, and release readiness checks. Zero fabricated scores.
pub fn calculate_product_health(
    disc: &ProjectDiscoveryReport,
    roadmap: &ProductRoadmap,
    release: &ReleaseReadinessReport,
) -> ProductHealthDashboard {
    let total_items = roadmap.items.len();
    let completed_items = roadmap
        .items
        .iter()
        .filter(|i| i.status == RoadmapItemStatus::Completed)
        .count();
    let approved_items = roadmap.items.iter().filter(|i| i.approved).count();

    let total_gates: usize = roadmap.items.iter().map(|i| i.quality_gates.len()).sum();
    let passed_gates: usize = roadmap
        .items
        .iter()
        .flat_map(|i| i.quality_gates.iter())
        .filter(|g| matches!(g.state, QualityGateState::Passed | QualityGateState::SkippedNotApplicable))
        .count();

    let test_gates_total = roadmap.items.len() * 2;
    let test_gates_passed = roadmap
        .items
        .iter()
        .flat_map(|i| i.quality_gates.iter())
        .filter(|g| {
            matches!(g.kind, QualityGateKind::UnitTests | QualityGateKind::IntegrationTests)
                && matches!(g.state, QualityGateState::Passed | QualityGateState::SkippedNotApplicable)
        })
        .count();

    let security_gates_total = roadmap.items.len();
    let security_gates_passed = roadmap
        .items
        .iter()
        .flat_map(|i| i.quality_gates.iter())
        .filter(|g| {
            g.kind == QualityGateKind::SecurityChecks
                && matches!(g.state, QualityGateState::Passed | QualityGateState::SkippedNotApplicable)
        })
        .count();

    let foundation_checks = [
        release.manifest_present,
        release.build_scripts_present,
        release.test_scripts_present,
        release.license_present,
        release.readme_present,
        release.ci_present,
        release.changelog_present,
        release.signing_ready,
    ];
    let release_passed = foundation_checks.iter().filter(|&&b| b).count();

    let metrics = vec![
        metric(
            "Feature completion",
            completed_items,
            total_items,
            "completed roadmap items / total roadmap items (requires all 10 quality gates passed)",
        ),
        metric(
            "Quality gate coverage",
            passed_gates,
            total_gates,
            "passed or N/A quality gates / total gates across all roadmap items",
        ),
        metric(
            "Roadmap approval",
            approved_items,
            total_items,
            "human-approved roadmap items / total roadmap items",
        ),
        metric(
            "Test verification health",
            test_gates_passed,
            test_gates_total,
            "passed UnitTests + IntegrationTests gates / (2 × roadmap items)",
        ),
        metric(
            "Security verification health",
            security_gates_passed,
            security_gates_total,
            "passed SecurityChecks gates / total roadmap items",
        ),
        metric(
            "Release readiness checks",
            release_passed,
            foundation_checks.len(),
            "satisfied checks among: manifest, build script, test script, LICENSE, README, CI/packaging, CHANGELOG, signing",
        ),
    ];

    ProductHealthDashboard {
        project_id: disc.project_id.clone(),
        product_name: disc.project_name.clone(),
        metrics,
        overall_note: format!(
            "Derived strictly from {} discovered file(s), {} open debt marker(s), {} roadmap item(s), and {} release blocker(s). No synthetic maturity score is fabricated.",
            disc.source_file_count,
            disc.debt_markers.len(),
            total_items,
            release.blockers.len(),
        ),
        calculated_at: Utc::now().to_rfc3339(),
    }
}
