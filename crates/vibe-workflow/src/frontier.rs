//! Selected-change observations. None of these predicates issues a step or grants approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

use std::{fmt::Display, path::Path};
use vibe_core::manifest::change::{CHANGES_DIR, CLOSURE_FILE};
use vibe_dialect::process::gates::GateStatus;
use vibe_requirements::{
    change::{
        Freshness, Named, OperationOutcome, WritablePreview, read_dialect_changes, resolve,
        review::{ChangeReviewReport, review_change},
    },
    process::{ArtifactState, ProcessStatus, process_status},
};
use vibe_safefs::Project;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::{SelectedWorkspace, Workspace};

pub mod area;
mod observe;
pub use observe::{RunWitness, TestSelection};

/// Absence of a prerequisite is different from evidence that fails its predicate.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub enum Blocked {
    #[error(
        "missing prerequisite: {0} (spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER); supply the missing input"
    )]
    Missing(String),
    #[error(
        "evidence failed: {0} (spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER); repair the selected evidence"
    )]
    Failed(String),
}
fn missing(detail: impl Display) -> Blocked {
    Blocked::Missing(detail.to_string())
}
fn failed(detail: impl Display) -> Blocked {
    Blocked::Failed(detail.to_string())
}

/// Reports from the selected consumer, retained in declaration order.
pub struct Observation {
    selected: SelectedWorkspace,
    process: ProcessStatus,
    review: ChangeReviewReport,
}

/// Before selection, do not discover a project or synthesize a process. For a named
/// change, resolve the open declaration before querying its actual selected process.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub fn observe(
    project: &Path,
    change: Option<&str>,
    actual_target: &str,
    today: &str,
) -> Result<Option<Observation>, Blocked> {
    let Some(id) = change else { return Ok(None) };
    let selected = Workspace::discover_selected(project).map_err(missing)?;
    let available = read_dialect_changes(&selected).map_err(missing)?;
    if let Named::Native(name) = resolve(&available, id).map_err(missing)? {
        if !available.native.iter().any(|n| n == name) {
            return Err(missing(id));
        }
        let closure = vibe_core::layout::current_specs_root()
            .join(CHANGES_DIR)
            .join(name)
            .join(CLOSURE_FILE);
        if Project::open(&selected.selected_root)
            .map_err(missing)?
            .read_source_bytes(&vibe_core::machine_json_path(&closure))
            .map_err(missing)?
            .is_some()
        {
            return Err(missing(format!("closed change {id}")));
        }
    }
    let process = process_status(&selected.selected_root, id, true).map_err(missing)?;
    let review = review_change(
        &selected,
        id,
        Some(actual_target),
        true,
        today,
        &HostTraceCoverage,
    )
    .map_err(missing)?;
    Ok(Some(Observation {
        selected,
        process,
        review,
    }))
}

impl Observation {
    pub fn process(&self) -> &ProcessStatus {
        &self.process
    }
    pub fn review(&self) -> &ChangeReviewReport {
        &self.review
    }

    /// Check artifact dependencies, then the required positive observations in their
    /// authored order. A review-recorded observation establishes presence only.
    pub fn prerequisites(&self, required_gates: &[&str]) -> Result<(), Blocked> {
        for artifact in &self.process.artifacts {
            if artifact.state != ArtifactState::Done {
                return Err(missing(artifact.missing.first().unwrap_or(&artifact.id)));
            }
        }
        let gates = self.process.gates.as_deref().unwrap_or_default();
        for gate in gates
            .iter()
            .filter(|g| required_gates.contains(&g.id.as_ref()))
        {
            match gate.status {
                GateStatus::Satisfied => (),
                GateStatus::NotApplicable => return Err(missing(&gate.id)),
                GateStatus::Unsatisfied => return Err(failed(&gate.id)),
            }
        }
        if let Some(id) = required_gates
            .iter()
            .find(|id| !gates.iter().any(|g| g.id == **id))
        {
            return Err(missing(id));
        }
        Ok(())
    }

    /// Fold eligibility is not owner approval. An empty plan is not a fresh operation.
    pub fn fold_ready(&self, subject: &str) -> Result<(), Blocked> {
        let report = &self.review;
        let oid = report
            .target_oid
            .as_deref()
            .ok_or_else(|| missing("target revision"))?;
        if oid != subject {
            return Err(failed("subject revision"));
        }
        if report.operations.is_empty() {
            return Err(missing("review operations"));
        }
        if !report.open_questions.is_empty() {
            return Err(failed("unresolved question"));
        }
        if report.aggregate_freshness != Freshness::Fresh
            || report.writable_preview != WritablePreview::CheckedOk
            || report.operations.iter().any(|op| {
                op.freshness != Freshness::Fresh || op.outcome == OperationOutcome::Refused
            })
        {
            return Err(failed("stale or refused operation"));
        }
        Ok(())
    }
}
