use crate::types::{
    ArchitectureReport, Complexity, EvidenceSource, GroundedStatement, ProductDefinitionDocument,
    ProductRoadmap, ProjectDiscoveryReport, RoadmapItem, RoadmapItemStatus, RoadmapTrack,
};
use chrono::Utc;

fn fact(path: &str, line: Option<usize>, excerpt: impl Into<String>, statement: impl Into<String>) -> GroundedStatement {
    GroundedStatement {
        statement: statement.into(),
        source: EvidenceSource::RepositoryFact {
            path: path.to_string(),
            line,
            excerpt: excerpt.into(),
        },
    }
}

fn proposed(rationale: impl Into<String>, statement: impl Into<String>) -> GroundedStatement {
    GroundedStatement {
        statement: statement.into(),
        source: EvidenceSource::ProposedImprovement {
            rationale: rationale.into(),
        },
    }
}

pub fn build_product_definition(
    disc: &ProjectDiscoveryReport,
    idea_summary: Option<&str>,
) -> ProductDefinitionDocument {
    let manifest_ref = disc.manifests.first().map(String::as_str).unwrap_or(".");
    let purpose = if let Some(idea) = idea_summary.map(str::trim).filter(|s| !s.is_empty()) {
        proposed("Derived from explicit user product intake description.", idea.to_string())
    } else {
        fact(
            manifest_ref,
            None,
            format!("Languages: {}; Frameworks: {}", disc.languages.join(", "), disc.frameworks.join(", ")),
            format!("Software product '{}' built with {}.", disc.project_name, disc.languages.join(", ")),
        )
    };

    let mut main_capabilities = Vec::new();
    if !disc.frontend_indicators.is_empty() {
        main_capabilities.push(fact(
            &disc.frontend_indicators[0],
            None,
            format!("{} UI source file(s)", disc.frontend_indicators.len()),
            "Interactive frontend user interface layer present.".to_string(),
        ));
    }
    if !disc.backend_indicators.is_empty() {
        main_capabilities.push(fact(
            &disc.backend_indicators[0],
            None,
            format!("{} backend/native source file(s)", disc.backend_indicators.len()),
            "Backend/native execution layer present.".to_string(),
        ));
    }
    if !disc.api_files.is_empty() {
        main_capabilities.push(fact(
            &disc.api_files[0],
            None,
            format!("{} API/IPC module(s)", disc.api_files.len()),
            "Structured API/IPC communication modules detected.".to_string(),
        ));
    }
    if !disc.schema_files.is_empty() {
        main_capabilities.push(fact(
            &disc.schema_files[0],
            None,
            format!("{} schema/migration file(s)", disc.schema_files.len()),
            "Persistent data schema/migration layer detected.".to_string(),
        ));
    }

    let mut risks = Vec::new();
    if disc.test_files.is_empty() {
        risks.push(proposed(
            "Discovery found zero test files; regressions may go undetected.",
            "Missing automated regression test coverage.".to_string(),
        ));
    }
    if disc.ci_and_deploy_files.is_empty() {
        risks.push(proposed(
            "Discovery found no CI/packaging definitions.",
            "Unverified build reproducibility and release packaging.".to_string(),
        ));
    }
    if !disc.debt_markers.is_empty() {
        let first = &disc.debt_markers[0];
        risks.push(fact(
            &first.path,
            Some(first.line),
            first.text.clone(),
            format!("{} unresolved TODO/FIXME/unimplemented marker(s) detected.", disc.debt_markers.len()),
        ));
    }

    ProductDefinitionDocument {
        product_name: disc.project_name.clone(),
        purpose,
        problem_statement: proposed(
            "Synthesized baseline until product owner specifies exact target pain points.",
            format!("Transform '{}' into a tested, documented, and release-ready software product.", disc.project_name),
        ),
        target_users: vec![proposed(
            "Confirm target persona before finalizing UX and onboarding scope.",
            "Primary engineers and end users operating this application locally.".to_string(),
        )],
        user_journeys: vec![
            proposed("Core product lifecycle baseline.", "Import/configure workspace -> execute core workflow -> inspect verified results.".to_string()),
        ],
        main_capabilities,
        feature_boundaries: vec![proposed(
            "Avoid silently expanding scope beyond verified repository facts.",
            "Only capabilities backed by tested modules and real data contracts may be declared supported.".to_string(),
        )],
        core_workflows: vec![
            fact(
                disc.entry_points.first().map(String::as_str).unwrap_or(manifest_ref),
                None,
                "Entry point discovery",
                format!("Primary execution starts from discovered entry point(s): {}.", disc.entry_points.iter().take(3).cloned().collect::<Vec<_>>().join(", ")),
            ),
        ],
        non_functional_requirements: vec![
            proposed("Standard production baseline.", "Deterministic startup, bounded memory usage, explicit offline/error states.".to_string()),
        ],
        security_requirements: vec![
            proposed("Local-first security baseline.", "Never commit or embed secrets; enforce workspace path bounds and explicit approvals for destructive actions.".to_string()),
        ],
        performance_requirements: vec![
            proposed("Ordinary laptop target.", "Keep UI non-blocking during long indexing, build, or test jobs.".to_string()),
        ],
        accessibility_requirements: vec![
            proposed("Desktop UX accessibility baseline.", "Keyboard navigation, focus management, readable contrast, and reduced-motion support.".to_string()),
        ],
        product_risks: risks,
        acceptance_criteria: vec![
            proposed("Definition of Done.", "All required quality gates pass with reproducible build and test evidence before release sign-off.".to_string()),
        ],
    }
}

pub fn build_architecture_report(disc: &ProjectDiscoveryReport) -> ArchitectureReport {
    let manifest_ref = disc.manifests.first().map(String::as_str).unwrap_or(".");
    let mut components = Vec::new();
    if !disc.backend_indicators.is_empty() {
        components.push(fact(&disc.backend_indicators[0], None, "Backend sources", format!("Backend layer ({} sampled files).", disc.backend_indicators.len())));
    }
    if !disc.frontend_indicators.is_empty() {
        components.push(fact(&disc.frontend_indicators[0], None, "Frontend sources", format!("Frontend layer ({} sampled files).", disc.frontend_indicators.len())));
    }
    if !disc.test_files.is_empty() {
        components.push(fact(&disc.test_files[0], None, "Test suite", format!("Verification suite ({} test files).", disc.test_files.len())));
    }

    let mut data_arch = Vec::new();
    if !disc.schema_files.is_empty() {
        for sf in disc.schema_files.iter().take(5) {
            data_arch.push(fact(sf, None, "Schema/migration", format!("Schema/migration artifact at {sf}.")));
        }
    } else {
        data_arch.push(proposed("No SQL/schema files detected.", "Define explicit versioned persistence schemas if durable state is required.".to_string()));
    }

    let mut api_design = Vec::new();
    for af in disc.api_files.iter().take(5) {
        api_design.push(fact(af, None, "API/IPC module", format!("API/IPC interface module at {af}.")));
    }

    let mut debt = Vec::new();
    for m in disc.debt_markers.iter().take(8) {
        debt.push(fact(&m.path, Some(m.line), m.text.clone(), format!("[{}] {}", m.marker, m.text)));
    }

    ArchitectureReport {
        system_overview: fact(
            manifest_ref,
            None,
            format!("{} files scanned", disc.source_file_count),
            format!(
                "Repository contains {} source/config file(s) across languages [{}] and frameworks [{}].",
                disc.source_file_count,
                disc.languages.join(", "),
                disc.frameworks.join(", ")
            ),
        ),
        components,
        data_architecture: data_arch,
        api_design,
        integration_architecture: vec![
            proposed("Keep module boundaries explicit.", "Route UI requests through typed IPC/API contracts with no direct filesystem bypasses.".to_string()),
        ],
        auth_design: if let Some(af) = disc.auth_files.first() {
            fact(af, None, "Auth/keyring module", format!("Auth/credential handling detected in {} file(s).", disc.auth_files.len()))
        } else {
            proposed("No auth files detected.", "If credentials are added, store them in OS keyring/vault rather than plaintext config.".to_string())
        },
        security_boundaries: vec![
            proposed("Defense-in-depth boundary.", "Untrusted input validation, path traversal checks, secret redaction, and explicit human approval for critical actions.".to_string()),
        ],
        deployment_architecture: if let Some(cf) = disc.ci_and_deploy_files.first() {
            fact(cf, None, "CI/packaging config", format!("CI/packaging artifacts detected ({}).", disc.ci_and_deploy_files.iter().take(3).cloned().collect::<Vec<_>>().join(", ")))
        } else {
            proposed("No packaging config found.", "Add reproducible build/packaging workflow and release checksum verification.".to_string())
        },
        observability_strategy: proposed(
            "Production supportability.",
            "Emit structured redacted logs, actionable error states, and explicit health checks.".to_string(),
        ),
        architectural_debt: debt,
        incompatible_components: Vec::new(),
    }
}

/// Build a dependency-aware roadmap across the 9 product tracks.
/// Never invents calendar delivery dates.
pub fn build_default_roadmap(disc: &ProjectDiscoveryReport) -> ProductRoadmap {
    let mut items = vec![
        RoadmapItem {
            id: "rm-foundation-audit".to_string(),
            track: RoadmapTrack::Foundation,
            title: "Verify build & manifest hygiene".to_string(),
            objective: "Confirm clean compilation, reproducible dependency lockfiles, and repository layout.".to_string(),
            user_value: "Reliable baseline for all downstream product changes.".to_string(),
            priority: 1,
            dependencies: Vec::new(),
            file_scope: disc.manifests.iter().take(3).cloned().collect(),
            technical_scope: format!("Validate manifests: {}", disc.manifests.join(", ")),
            acceptance_criteria: vec!["All primary build/typecheck scripts exit 0.".to_string()],
            test_strategy: "Execute manifest build and typecheck commands.".to_string(),
            risk: "Toolchain or dependency drift across developer machines.".to_string(),
            complexity: Complexity::Small,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "architect".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
        RoadmapItem {
            id: "rm-core-architecture".to_string(),
            track: RoadmapTrack::CoreProduct,
            title: "Consolidate core domain workflows".to_string(),
            objective: "Complete core end-to-end backend/frontend contracts grounded in discovered entry points.".to_string(),
            user_value: "Core user journeys execute reliably with real persistence.".to_string(),
            priority: 2,
            dependencies: vec!["rm-foundation-audit".to_string()],
            file_scope: disc.entry_points.iter().take(4).cloned().collect(),
            technical_scope: "Stabilize primary data flows and eliminate stubbed responses.".to_string(),
            acceptance_criteria: vec!["Core workflow persists and recovers state across restarts.".to_string()],
            test_strategy: "Integration tests against isolated temporary storage.".to_string(),
            risk: "Cross-module coupling or schema migration edge cases.".to_string(),
            complexity: Complexity::Large,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "developer".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
        RoadmapItem {
            id: "rm-reliability-tests".to_string(),
            track: RoadmapTrack::Reliability,
            title: "Expand automated regression coverage".to_string(),
            objective: if disc.test_files.is_empty() {
                "Establish unit and integration test suites (none currently detected).".to_string()
            } else {
                format!("Harden and extend {} existing test file(s) with failure-path assertions.", disc.test_files.len())
            },
            user_value: "Prevents silent regressions and verifies edge cases before shipping.".to_string(),
            priority: 2,
            dependencies: vec!["rm-core-architecture".to_string()],
            file_scope: disc.test_files.iter().take(4).cloned().collect(),
            technical_scope: "Cover offline errors, corrupt state recovery, and boundary conditions.".to_string(),
            acceptance_criteria: vec!["Automated test suites pass with zero skipped critical checks.".to_string()],
            test_strategy: "CI and local isolated test execution.".to_string(),
            risk: "Flaky async timing assertions.".to_string(),
            complexity: Complexity::Medium,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "tester".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
        RoadmapItem {
            id: "rm-security-audit".to_string(),
            track: RoadmapTrack::Security,
            title: "Security boundary & secret hygiene audit".to_string(),
            objective: "Audit credential handling, path validation, approval gates, and dependency exposure.".to_string(),
            user_value: "Protects user credentials, local files, and destructive system actions.".to_string(),
            priority: 1,
            dependencies: vec!["rm-foundation-audit".to_string()],
            file_scope: disc.auth_files.iter().take(4).cloned().collect(),
            technical_scope: "Verify zero plaintext secrets, traversal blocking, and secret-redacted logs.".to_string(),
            acceptance_criteria: vec!["No plaintext secrets persisted; negative security tests pass.".to_string()],
            test_strategy: "Static review and negative boundary unit tests.".to_string(),
            risk: "Hidden secret leaks in logs or unvalidated IPC paths.".to_string(),
            complexity: Complexity::Medium,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "security_engineer".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
        RoadmapItem {
            id: "rm-ux-verify".to_string(),
            track: RoadmapTrack::Ux,
            title: "UI accessibility & visual verification".to_string(),
            objective: "Verify loading/empty/error states, keyboard focus, and reduced-motion compliance.".to_string(),
            user_value: "Clear, responsive, approachable product experience.".to_string(),
            priority: 3,
            dependencies: vec!["rm-core-architecture".to_string()],
            file_scope: disc.frontend_indicators.iter().take(4).cloned().collect(),
            technical_scope: "Run visual observation and interaction verification via ALPHA VISION where supported.".to_string(),
            acceptance_criteria: vec!["Zero console errors and verified UI states across target resolutions.".to_string()],
            test_strategy: "ALPHA VISION observation + manual accessibility check.".to_string(),
            risk: "Platform-specific DPI scaling or rendering differences.".to_string(),
            complexity: Complexity::Medium,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "reviewer".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
        RoadmapItem {
            id: "rm-docs-sync".to_string(),
            track: RoadmapTrack::EssentialFunctionality,
            title: "Synchronize product & developer documentation".to_string(),
            objective: "Ensure README, architecture, quick start, API reference, and troubleshooting match real code.".to_string(),
            user_value: "Users and contributors can install, run, and extend accurately.".to_string(),
            priority: 3,
            dependencies: vec!["rm-core-architecture".to_string()],
            file_scope: disc.doc_files.iter().take(4).cloned().collect(),
            technical_scope: "Generate grounded docs preserving existing licenses and notices.".to_string(),
            acceptance_criteria: vec!["Documented commands and capabilities match verified behavior.".to_string()],
            test_strategy: "Follow documented quick-start steps in a clean environment.".to_string(),
            risk: "Stale instructions describing unimplemented features.".to_string(),
            complexity: Complexity::Small,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "documentation_engineer".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
        RoadmapItem {
            id: "rm-release-readiness".to_string(),
            track: RoadmapTrack::Release,
            title: "Packaging, checksums & human release sign-off".to_string(),
            objective: "Verify installer/build artifacts, SHA-256 checksums, release notes, and signing checklist.".to_string(),
            user_value: "Safe, auditable distribution with no accidental auto-publish.".to_string(),
            priority: 4,
            dependencies: vec![
                "rm-reliability-tests".to_string(),
                "rm-security-audit".to_string(),
                "rm-ux-verify".to_string(),
                "rm-docs-sync".to_string(),
            ],
            file_scope: disc.ci_and_deploy_files.iter().take(4).cloned().collect(),
            technical_scope: "Produce artifact checksums and wait for explicit human release approval.".to_string(),
            acceptance_criteria: vec!["All blockers resolved and explicit human sign-off recorded.".to_string()],
            test_strategy: "Clean install/upgrade/uninstall check plus checksum verification.".to_string(),
            risk: "Missing code-signing certificate or packaging toolchain.".to_string(),
            complexity: Complexity::Medium,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "orchestrator".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        },
    ];

    if !disc.debt_markers.is_empty() {
        items.push(RoadmapItem {
            id: "rm-debt-cleanup".to_string(),
            track: RoadmapTrack::Performance,
            title: format!("Resolve {} discovered TODO/FIXME markers", disc.debt_markers.len()),
            objective: "Triage and resolve or track incomplete source markers found during discovery.".to_string(),
            user_value: "Eliminates hidden rough edges and unimplemented branches.".to_string(),
            priority: 3,
            dependencies: vec!["rm-foundation-audit".to_string()],
            file_scope: disc.debt_markers.iter().take(5).map(|d| d.path.clone()).collect(),
            technical_scope: "Convert critical markers to tracked fixes or explicit documented limitations.".to_string(),
            acceptance_criteria: vec!["Zero unverified TODO/unimplemented paths on critical user flows.".to_string()],
            test_strategy: "Targeted regression tests for each resolved marker.".to_string(),
            risk: "Scope creep if unrelated legacy markers are rewritten blindly.".to_string(),
            complexity: Complexity::Medium,
            approved: false,
            status: RoadmapItemStatus::Proposed,
            owner_role: "developer".to_string(),
            quality_gates: RoadmapItem::default_gates(),
            vision_verification: None,
        });
    }

    ProductRoadmap {
        items,
        last_updated: Utc::now().to_rfc3339(),
    }
}
