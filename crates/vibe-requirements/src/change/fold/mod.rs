//! Fold: applying the operations of a change to its documents (PROP-080 section 5).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS");
mod conflicts;
mod effect;
mod invariants;
mod plan;
mod report;
pub use plan::{FoldEvaluation, TouchedUnit, plan_fold};
pub use report::{FOLD_PLAN_PROTOCOL, FoldPlan, OperationOutcome, PlannedOperation, WouldDrop};
