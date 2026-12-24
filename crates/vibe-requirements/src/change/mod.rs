#![deny(unsafe_code)]
//! Authored changes: read-only observation and planning, except that `fold` and
//! `close` write project files under the fold rules of PROP-080; no scheduler.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SAVED-READ");
mod landing;
pub use landing::{LandingEntry, LandingMap};
mod merge;
pub use merge::merge_gate;
mod close;
pub mod lifecycle;
pub mod op;
pub mod scaffold;
pub use close::{
    CLOSE_PROTOCOL, CloseOutcome, CloseReport, abandon_change, close_change, close_dialect_change,
};
#[cfg(test)]
mod close_cases;
#[cfg(test)]
mod close_dialect_cases;

mod fold;
pub use fold::{
    DialectFold, FOLD_PLAN_PROTOCOL, FOLD_RESULT_PROTOCOL, FoldEvaluation, FoldInput, FoldOutcome,
    FoldPlan, FoldResult, IdentityPolicy, OperationOutcome, PlannedOperation, ResultOperation,
    TouchedUnit, WouldDrop, WritablePreview, apply_dialect_fold, apply_fold, archive_name,
    plan_dialect_fold, plan_fold, plan_input,
};
#[cfg(test)]
mod fold_apply_cases;
#[cfg(test)]
mod fold_conflict_cases;
#[cfg(test)]
mod fold_dialect_apply_cases;
#[cfg(test)]
mod fold_dialect_cases;
#[cfg(test)]
mod fold_dialect_patch_cases;
#[cfg(test)]
mod fold_effect_cases;
#[cfg(test)]
mod fold_mount_cases;
#[cfg(test)]
mod fold_plan_cases;
#[cfg(test)]
mod fold_rule_cases;
#[cfg(test)]
mod fold_title_cases;

mod pin_dialect;
pub use pin_dialect::{DialectPins, plan_dialect_pins};
#[cfg(test)]
mod dialect_pin_cases;

mod freshness;
pub(crate) use freshness::pin_freshness;
pub use freshness::{
    Freshness, OperationState, PIN_PROTOCOL, PinReport, PinRow, change_freshness, operation_states,
    plan_pins,
};
#[cfg(test)]
mod freshness_cases;

mod model;
pub(crate) use model::read_operation_documents;
pub use model::{
    ChangeModel, CurrentDocument, DialectChange, DialectChanges, DialectSourceRead, DocumentForm,
    DocumentSet, HeldChange, HeldChangeRead, ModelError, Named, PayloadUnit,
    dialect_operation_states, read_change_model, read_dialect_changes, read_documents, resolve,
};
#[cfg(test)]
mod dialect_change_cases;
#[cfg(test)]
mod documents_cases;
#[cfg(test)]
mod overlay_target_cases;
pub use vibe_core::manifest::change::{BasePin, Operation, OperationClass};
#[cfg(test)]
mod model_cases;

pub mod evaluation;
pub mod replay;
pub mod review;

mod read;
pub use read::{SavedChange, SavedChangeError, plan_saved_change_migration, read_saved_change};
#[cfg(test)]
mod m_02_b_1_cases;

mod identity;
pub use identity::ChangeIdentityAnalysis;
#[cfg(test)]
mod m_02_b_2_cases;

mod drift;
pub use drift::{CaptureStatus, ChangeCaptureRow, ChangeCitationRow, ChangeOriginRow};
mod check;
#[cfg(test)]
mod check_freshness_cases;
pub use check::{CHANGE_CHECK_PROTOCOL, ChangeCheck, ChangeCheckRow, check_changes};
#[cfg(test)]
mod drift_cases;

mod report;
pub use report::{
    CHANGE_LIST_PROTOCOL, CHANGE_REPORT_PROTOCOL, ChangeDocumentRow, ChangeList, ChangeListRow,
    ChangeNeedRow, ChangeReport, ChangeWorkRow, DIALECT_CHANGE_REPORT_PROTOCOL,
    DialectChangeReport, DialectOperationRow, ShownChange, change_report, list_changes,
    show_change,
};
#[cfg(test)]
mod dialect_list_cases;
#[cfg(test)]
mod report_cases;

mod capture;
pub use capture::{OriginCapture, OriginCaptureError, capture_origin};
#[cfg(test)]
mod capture_cases;
