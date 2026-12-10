specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT");

use super::{GitBases, OpenQuestion, QuestionMetadataError, diff, open_questions};
use crate::change::{
    BasePin, Freshness, Operation, OperationOutcome, PlannedOperation, WouldDrop, WritablePreview,
    evaluation::{EvaluationSource, HeldEvaluation, evaluate},
    fold::OperationView,
    model::split_address,
    replay::ReplayError,
};
use crate::coverage::{
    CoverageRow, CoverageSnapshot, coverage_for_evaluation,
    provider::{CoverageError, TraceCoverageProvider},
};
use serde::Serialize;
use std::collections::BTreeMap;
use vibe_dialect::Diagnostic;
use vibe_specdoc::{section_xml, unit_digest};
use vibe_workspace::SelectedWorkspace;

/// The ordered review of one fold, with no separate verdict.
#[derive(Debug, Serialize)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-IS-NOT-A-VERDICT"
)]
pub struct ChangeReviewReport {
    pub protocol: &'static str,
    pub change: String,
    pub target_ref: String,
    pub target_oid: Option<String>,
    pub aggregate_freshness: Freshness,
    pub writable_preview: WritablePreview,
    pub operations: Vec<ReviewOperation>,
    pub affected_addresses: Vec<String>,
    pub new_addresses: Vec<String>,
    pub would_drop: Vec<WouldDrop>,
    pub open_questions: Vec<OpenQuestion>,
    pub coverage: Option<Vec<CoverageRow>>,
    pub coverage_snapshot: Option<CoverageSnapshot>,
    pub diagnostics: Vec<Diagnostic>,
}

/// One operation, showing its evaluated sections and declared destinations.
#[derive(Debug, Serialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS"
)]
pub struct ReviewOperation {
    pub id: String,
    pub class: &'static str,
    pub target: String,
    pub parent: Option<String>,
    pub old_parent: Option<String>,
    pub rename_target: Option<String>,
    pub freshness: Freshness,
    pub outcome: OperationOutcome,
    pub code: Option<String>,
    pub base_pin: Option<String>,
    pub current_digest: Option<String>,
    pub planned_digest: Option<String>,
    pub diff_mode: &'static str,
    pub pinned_base_status: Option<String>,
    pub before_text: Option<String>,
    pub after_text: Option<String>,
    pub pinned_base_text: Option<String>,
    pub unified_diff: Option<String>,
}

/// A refusal to evaluate the change or to read a requested review input.
#[derive(Debug, thiserror::Error)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND")]
pub enum ReviewError {
    #[error(transparent)]
    Replay(#[from] ReplayError),
    #[error(transparent)]
    QuestionMetadata(#[from] QuestionMetadataError),
    #[error(transparent)]
    Coverage(#[from] CoverageError),
}

fn historical(
    bases: &GitBases,
    selected: &SelectedWorkspace,
    input: &HeldEvaluation,
    op: &Operation,
    pin: &str,
) -> Option<String> {
    let (document, id) = split_address(&op.target)?;
    let id = id?;
    match &input.source {
        EvaluationSource::Native(_) => bases.native(input, &document, &id, pin),
        EvaluationSource::Dialect { source, .. } => {
            let prefix = selected
                .workspace
                .root
                .strip_prefix(&input.repository_root)
                .ok()?;
            bases.dialect(
                source,
                &vibe_core::machine_json_path(prefix),
                selected.selected.as_str(),
                &document,
                &id,
                pin,
            )
        }
    }
}

fn operation(
    row: &PlannedOperation,
    op: &Operation,
    view: &OperationView,
    base: Option<&str>,
    document_text: Option<String>,
) -> ReviewOperation {
    let before_text = view.before.as_ref().map(section_xml);
    let after_text = document_text.or_else(|| view.after.as_ref().map(section_xml));
    let fields = diff(
        before_text.as_deref(),
        after_text.as_deref(),
        row.base.as_deref(),
        base,
        row.outcome,
    );
    ReviewOperation {
        id: row.id.clone(),
        class: row.class,
        target: row.target.clone(),
        parent: row.parent.clone(),
        old_parent: view.old_parent.clone(),
        rename_target: op.to_key.clone(),
        freshness: row.freshness,
        outcome: row.outcome,
        code: row.code.map(str::to_owned),
        base_pin: row.base.clone(),
        current_digest: view.before.as_ref().map(unit_digest),
        planned_digest: view.after.as_ref().map(unit_digest),
        diff_mode: fields.diff_mode,
        pinned_base_status: fields.pinned_base_status.map(str::to_owned),
        before_text,
        after_text,
        pinned_base_text: fields.pinned_base_text,
        unified_diff: fields.unified_diff,
    }
}

/// Evaluate a change once and project its ordered operations, optionally joining coverage.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-POWERED-BY-FOLD"
)]
pub fn review_change(
    selected: &SelectedWorkspace,
    id: &str,
    against: Option<&str>,
    with_coverage: bool,
    today: &str,
    provider: &dyn TraceCoverageProvider,
) -> Result<ChangeReviewReport, ReviewError> {
    let input = evaluate(selected, id, against, today)?;
    project(selected, input, with_coverage, provider)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
fn project(
    selected: &SelectedWorkspace,
    input: HeldEvaluation,
    with_coverage: bool,
    provider: &dyn TraceCoverageProvider,
) -> Result<ChangeReviewReport, ReviewError> {
    let questions = open_questions(selected, &input.source)?;
    let declared = match &input.source {
        EvaluationSource::Native(model) => &model.operations,
        EvaluationSource::Dialect { change, .. } => &change.operations,
    };
    let by_id: BTreeMap<_, _> = declared.iter().map(|op| (op.id.as_str(), op)).collect();
    let target_anchored = matches!(&input.source, EvaluationSource::Dialect { source, .. }
        if source.anchor == vibe_core::manifest::SourceAnchor::Target);
    let mut bases = None;
    let fold = &input.evaluation;
    let operations = fold
        .plan
        .operations
        .iter()
        .map(|row| {
            let op = by_id[row.id.as_str()];
            let base = match &op.base {
                BasePin::Digest(pin) if !target_anchored => historical(
                    bases.get_or_insert_with(|| {
                        GitBases::capture(&input.repository_root, input.target_oid.as_deref())
                    }),
                    selected,
                    &input,
                    op,
                    pin,
                ),
                _ => None,
            };
            let Some(view) = fold.operation_view(&row.id) else {
                unreachable!("every planned operation has a captured view")
            };
            let document_text = (op.class == crate::change::OperationClass::AddDoc)
                .then(|| {
                    split_address(&op.target)
                        .and_then(|(d, _)| fold.documents.get(&d))
                        .map(vibe_specdoc::to_xml)
                })
                .flatten();
            let mut result = operation(row, op, &view, base.as_deref(), document_text);
            if target_anchored && result.pinned_base_status.is_some() {
                result.pinned_base_status = Some("unavailable-target-anchored".into());
            }
            result
        })
        .collect();
    let (coverage, coverage_snapshot) = if with_coverage {
        let report = coverage_for_evaluation(
            &selected.selected_root,
            &fold.plan.change,
            &fold.affected_addresses,
            &fold.new_addresses,
            &input.target,
            &input.witness,
            provider,
        )?;
        (Some(report.rows), Some(report.snapshot))
    } else {
        (None, None)
    };
    let fold = input.evaluation;
    Ok(ChangeReviewReport {
        protocol: "vibe-change-review/1",
        change: fold.plan.change,
        target_ref: input.target_ref,
        target_oid: input.target_oid,
        aggregate_freshness: fold.plan.freshness,
        writable_preview: fold.writable_preview,
        operations,
        affected_addresses: fold.affected_addresses,
        new_addresses: fold.new_addresses,
        would_drop: fold.plan.would_drop,
        open_questions: questions,
        coverage,
        coverage_snapshot,
        diagnostics: fold.plan.diagnostics,
    })
}

#[cfg(test)]
#[path = "report_cases.rs"]
mod cases;
