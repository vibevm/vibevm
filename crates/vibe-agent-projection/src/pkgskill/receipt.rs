#![deny(unsafe_code)]
//! Strict ownership receipts, durable staging, capability-safe mutation, and
//! R1-style per-file reconciliation for the automatic project-scope
//! package-skill binding.

#[path = "receipt/activation.rs"]
mod activation;
#[path = "receipt/delete.rs"]
mod delete;
#[cfg(test)]
pub(crate) use activation::project_activation;
pub(crate) use activation::{
    effective_binding, project_group_activation, project_group_intent, project_intent_for_target,
    project_remove, project_status, project_subset,
};
pub(crate) use delete::remove_batch;

#[path = "receipt/containment.rs"]
mod containment;
#[path = "receipt/nofollow.rs"]
mod nofollow;
#[path = "receipt/reconcile.rs"]
mod reconcile;
#[path = "receipt/recover.rs"]
mod recover;
#[path = "receipt/rename.rs"]
mod rename;
#[path = "receipt/stage.rs"]
mod stage;
#[path = "receipt/state.rs"]
mod state;
#[path = "receipt/transaction.rs"]
mod transaction;

pub(super) use containment::{
    FoldKey, ensure_no_follow_walk, fold_key, judge_selection, paths_overlap,
};
pub(crate) use reconcile::{reconcile_binding, reconcile_vanished};
pub(crate) use recover::recover_pending;
pub(crate) use state::{
    check_receipt_project_root, probe_binding, probe_recovered, probe_vanished,
    receipt_exists_project_root,
};

#[cfg(test)]
#[path = "receipt/concurrency_tests.rs"]
mod concurrency_tests;

#[cfg(test)]
#[path = "receipt/portability_red_tests.rs"]
mod portability_red_tests;

#[cfg(test)]
#[path = "receipt/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "receipt/transaction_red_tests.rs"]
mod transaction_red_tests;

#[cfg(test)]
#[path = "receipt/stage_residue_tests.rs"]
mod stage_residue_tests;

#[cfg(test)]
#[path = "receipt/activation_tests.rs"]
mod activation_tests;
