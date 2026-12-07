//! Fold: applying the operations of a change to its documents (PROP-080 section 5).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS");
#[cfg(test)]
mod address_cases;
mod addresses;
mod apply;
mod conflicts;
mod created;
mod dialect;
mod dialect_apply;
mod dialect_patch;
mod effect;
pub(crate) use created::created_matches;
mod input;
mod invariants;
mod plan;
mod preflight;
mod report;
#[cfg(test)]
mod view_cases;
mod views;
pub use views::OperationView;
mod write;
#[cfg(test)]
mod write_cases;
pub use apply::{FOLD_RESULT_PROTOCOL, FoldOutcome, FoldResult, ResultOperation, apply_fold};
pub use dialect::{DialectFold, archive_name, plan_dialect_fold};
pub use dialect_apply::apply_dialect_fold;
pub(crate) use dialect_patch::patch_fold;
pub use input::{FoldInput, IdentityPolicy};
pub use plan::{FoldEvaluation, TouchedUnit, plan_fold, plan_input};
pub use preflight::WritablePreview;
pub use report::{FOLD_PLAN_PROTOCOL, FoldPlan, OperationOutcome, PlannedOperation, WouldDrop};
