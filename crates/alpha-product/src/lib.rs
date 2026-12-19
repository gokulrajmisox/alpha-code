#![forbid(unsafe_code)]

pub mod discovery;
pub mod docs_gen;
pub mod health;
pub mod intelligence;
pub mod release;
pub mod roadmap;
pub mod store;
pub mod types;

pub use discovery::discover_project;
pub use docs_gen::{DocKind, GeneratedDoc, generate_documentation_draft};
pub use health::calculate_product_health;
pub use intelligence::{build_architecture_report, build_default_roadmap, build_product_definition};
pub use release::evaluate_release_readiness;
pub use roadmap::{
    FileScopeConflict, RoadmapValidation, approve_roadmap_item, roadmap_to_versioned_plan,
    update_quality_gate, validate_roadmap,
};
pub use store::{
    ProductLifecycleEngine, RecoveryPlan, ScenarioAResult, ScenarioBTaskPackage,
    record_scenario_c_vision_verification, run_scenario_a_repo_understanding,
    run_scenario_b_prepare_task_execution, run_scenario_d_failure_recovery,
};
pub use types::*;
