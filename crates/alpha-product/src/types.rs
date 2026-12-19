use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IntakeMode {
    #[default]
    ExistingRepository,
    ExistingLocalProject,
    NewProductIdea,
    Modernization,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvidenceSource {
    RepositoryFact {
        path: String,
        line: Option<usize>,
        excerpt: String,
    },
    ProposedImprovement {
        rationale: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroundedStatement {
    pub statement: String,
    pub source: EvidenceSource,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DebtMarker {
    pub path: String,
    pub line: usize,
    pub marker: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectDiscoveryReport {
    pub project_id: String,
    pub project_name: String,
    pub root_path: String,
    pub intake_mode: IntakeMode,
    pub repo_revision: Option<String>,
    pub detected_version: Option<String>,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub manifests: Vec<String>,
    pub entry_points: Vec<String>,
    pub backend_indicators: Vec<String>,
    pub frontend_indicators: Vec<String>,
    pub api_files: Vec<String>,
    pub schema_files: Vec<String>,
    pub auth_files: Vec<String>,
    pub test_files: Vec<String>,
    pub doc_files: Vec<String>,
    pub config_files: Vec<String>,
    pub ci_and_deploy_files: Vec<String>,
    pub license_files: Vec<String>,
    pub build_scripts: Vec<String>,
    pub test_scripts: Vec<String>,
    pub source_file_count: usize,
    pub excluded_file_count: usize,
    pub debt_markers: Vec<DebtMarker>,
    pub exists_summary: Vec<String>,
    pub incomplete_summary: Vec<String>,
    pub missing_summary: Vec<String>,
    pub discovered_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProductDefinitionDocument {
    pub product_name: String,
    pub purpose: GroundedStatement,
    pub problem_statement: GroundedStatement,
    pub target_users: Vec<GroundedStatement>,
    pub user_journeys: Vec<GroundedStatement>,
    pub main_capabilities: Vec<GroundedStatement>,
    pub feature_boundaries: Vec<GroundedStatement>,
    pub core_workflows: Vec<GroundedStatement>,
    pub non_functional_requirements: Vec<GroundedStatement>,
    pub security_requirements: Vec<GroundedStatement>,
    pub performance_requirements: Vec<GroundedStatement>,
    pub accessibility_requirements: Vec<GroundedStatement>,
    pub product_risks: Vec<GroundedStatement>,
    pub acceptance_criteria: Vec<GroundedStatement>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArchitectureReport {
    pub system_overview: GroundedStatement,
    pub components: Vec<GroundedStatement>,
    pub data_architecture: Vec<GroundedStatement>,
    pub api_design: Vec<GroundedStatement>,
    pub integration_architecture: Vec<GroundedStatement>,
    pub auth_design: GroundedStatement,
    pub security_boundaries: Vec<GroundedStatement>,
    pub deployment_architecture: GroundedStatement,
    pub observability_strategy: GroundedStatement,
    pub architectural_debt: Vec<GroundedStatement>,
    pub incompatible_components: Vec<GroundedStatement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadmapTrack {
    Foundation,
    CoreProduct,
    EssentialFunctionality,
    Reliability,
    Security,
    Ux,
    Performance,
    Integrations,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoadmapItemStatus {
    #[default]
    Proposed,
    Approved,
    InProgress,
    Blocked,
    Completed,
    Deferred,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Complexity {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityGateKind {
    RequirementsReview,
    ArchitectureReview,
    Implementation,
    CompileAndTypeCheck,
    UnitTests,
    IntegrationTests,
    SecurityChecks,
    UxVerification,
    CodeReview,
    AcceptanceCriteria,
}

impl QualityGateKind {
    pub fn all() -> [QualityGateKind; 10] {
        [
            Self::RequirementsReview,
            Self::ArchitectureReview,
            Self::Implementation,
            Self::CompileAndTypeCheck,
            Self::UnitTests,
            Self::IntegrationTests,
            Self::SecurityChecks,
            Self::UxVerification,
            Self::CodeReview,
            Self::AcceptanceCriteria,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualityGateState {
    #[default]
    Pending,
    Passed,
    Failed,
    SkippedNotApplicable,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QualityGateRecord {
    pub kind: QualityGateKind,
    pub state: QualityGateState,
    pub evidence: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttachedVisionVerification {
    pub task_id: String,
    pub passed: bool,
    pub summary: String,
    pub pixel_diff_ratio: f32,
    pub unexpected_dialog_detected: bool,
    pub verified_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadmapItem {
    pub id: String,
    pub track: RoadmapTrack,
    pub title: String,
    pub objective: String,
    pub user_value: String,
    pub priority: u8, // 1 = highest
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub file_scope: Vec<String>,
    pub technical_scope: String,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    pub test_strategy: String,
    pub risk: String,
    pub complexity: Complexity,
    pub approved: bool,
    pub status: RoadmapItemStatus,
    pub owner_role: String,
    pub quality_gates: Vec<QualityGateRecord>,
    #[serde(default)]
    pub vision_verification: Option<AttachedVisionVerification>,
}

impl RoadmapItem {
    pub fn default_gates() -> Vec<QualityGateRecord> {
        QualityGateKind::all()
            .into_iter()
            .map(|kind| QualityGateRecord {
                kind,
                state: QualityGateState::Pending,
                evidence: None,
                updated_at: None,
            })
            .collect()
    }

    pub fn required_gates_passed(&self) -> bool {
        self.quality_gates
            .iter()
            .all(|g| matches!(g.state, QualityGateState::Passed | QualityGateState::SkippedNotApplicable))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProductRoadmap {
    pub items: Vec<RoadmapItem>,
    pub last_updated: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArtifactChecksum {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReleaseReadinessReport {
    pub version_detected: Option<String>,
    pub build_scripts_present: bool,
    pub test_scripts_present: bool,
    pub manifest_present: bool,
    pub license_present: bool,
    pub changelog_present: bool,
    pub readme_present: bool,
    pub ci_present: bool,
    pub signing_ready: bool,
    pub checksums: Vec<ArtifactChecksum>,
    pub blockers: Vec<String>,
    pub completed_features: usize,
    pub total_features: usize,
    pub requires_human_approval: bool,
    pub ready_for_human_signoff: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthMetric {
    pub name: String,
    pub score_pct: Option<f32>,
    pub numerator: usize,
    pub denominator: usize,
    pub formula_explanation: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProductHealthDashboard {
    pub project_id: String,
    pub product_name: String,
    pub metrics: Vec<HealthMetric>,
    pub overall_note: String,
    pub calculated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProductWorkspaceState {
    pub project_id: String,
    pub intake_mode: IntakeMode,
    pub idea_summary: Option<String>,
    pub discovery: ProjectDiscoveryReport,
    pub definition: ProductDefinitionDocument,
    pub architecture: ArchitectureReport,
    pub roadmap: ProductRoadmap,
    pub release: ReleaseReadinessReport,
    pub health: ProductHealthDashboard,
    #[serde(default)]
    pub generated_docs: BTreeMap<String, String>,
    pub updated_at: String,
}
