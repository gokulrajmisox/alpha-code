//! Server-side autonomous quality gate wrapping [`QualityEngine`] and running
//! asynchronous verification checks (`cargo check`, `cargo test`, `clippy`, etc.).

use crate::plan::VersionedPlan;
use alpha_swarm_core::{
    CheckExecutionResult, CompletionGatePolicy, CompletionVerdict, QualityEngine,
    VerificationCheckKind, VerificationSubmission,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

#[derive(Clone, Default)]
pub(crate) struct ServerQualityEngine {
    engines: Arc<RwLock<HashMap<String, QualityEngine>>>,
}

impl ServerQualityEngine {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) async fn register_task(
        &self,
        swarm_id: &str,
        task_id: &str,
        implementer_session_id: &str,
        policy: CompletionGatePolicy,
    ) {
        let mut map = self.engines.write().await;
        map.entry(swarm_id.to_string())
            .or_default()
            .register_task(task_id, implementer_session_id, policy);
    }

    pub(crate) async fn submit_verification(
        &self,
        swarm_id: &str,
        submission: VerificationSubmission,
    ) -> Result<(), String> {
        let mut map = self.engines.write().await;
        map.entry(swarm_id.to_string())
            .or_default()
            .submit_verification(submission)
    }

    pub(crate) async fn evaluate_and_enforce(
        &self,
        swarm_id: &str,
        task_id: &str,
        plan: &mut VersionedPlan,
    ) -> Result<CompletionVerdict, String> {
        let verdict = {
            let map = self.engines.read().await;
            map.get(swarm_id)
                .map(|engine| engine.evaluate_completion(task_id))
                .unwrap_or_else(|| CompletionVerdict::RejectedSelfVerification {
                    reason: format!("No quality gate registered for swarm '{swarm_id}'."),
                })
        };
        if matches!(verdict, CompletionVerdict::Failed { .. }) {
            let _ = QualityEngine::inject_corrective_tasks(plan, task_id, &verdict)?;
        }
        Ok(verdict)
    }
}

/// Run an automated verification command in `working_dir` asynchronously and
/// capture a bounded output tail (last 2000 chars).
pub(crate) async fn run_automated_check(
    working_dir: &Path,
    check_kind: VerificationCheckKind,
    program: &str,
    args: &[&str],
) -> CheckExecutionResult {
    let start = Instant::now();
    let mut cmd = crate::env::tokio_command(program);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let command_str = if args.is_empty() {
        program.to_string()
    } else {
        format!("{program} {}", args.join(" "))
    };

    match cmd.current_dir(working_dir).args(args).output().await {
        Ok(output) => {
            let exit_code = output.status.code().unwrap_or(-1);
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let trimmed = combined.trim();
            let char_count = trimmed.chars().count();
            let summary_tail = if char_count > 2000 {
                trimmed.chars().skip(char_count - 2000).collect()
            } else {
                trimmed.to_string()
            };
            CheckExecutionResult {
                check_kind,
                command: command_str,
                exit_code,
                passed: output.status.success(),
                duration_ms: start.elapsed().as_millis() as u64,
                summary_tail,
            }
        }
        Err(err) => CheckExecutionResult {
            check_kind,
            command: command_str,
            exit_code: -1,
            passed: false,
            duration_ms: start.elapsed().as_millis() as u64,
            summary_tail: format!("Failed to spawn check process: {err}"),
        },
    }
}
