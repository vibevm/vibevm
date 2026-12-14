//! Versioned, repository-local worktree family and intent journal.
//!
//! ```no_run
//! use vibe_wt::family::{FamilyStore, reconcile};
//! let store = FamilyStore::new(std::path::Path::new("/repo/.git"));
//! let family = reconcile(&store)?;
//! # Ok::<(), vibe_wt::WtError>(())
//! ```
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
mod backend;
mod init;
mod inventory;
mod journal;
mod lock;
pub(crate) mod merge_target;
mod migration;
mod model;
mod reconcile;
pub(crate) mod remove_exec;
pub(crate) mod remove_plan;
pub(crate) mod render;
pub(crate) mod reparent_hydrate;
mod shadow;
mod store;
#[cfg(test)]
mod tests;
pub(crate) mod transfer;
mod transfer_files;
mod validate;

pub use init::{InitReport, ensure_initialized, is_readonly_fs_error};
pub use journal::{
    cancel_pending, commit_create, commit_remove, mark_partial, mark_phase, reparent_node,
    reserve_create, reserve_remove,
};
pub use jsonslug::ProjectionStatus;
pub use model::{
    FamilyDocument, FamilyNode, FamilySelector, PendingKind, PendingOp, PendingPhase, TransferMode,
};
pub use reconcile::{overlay_live_inventory, reconcile, register_added_worktree};
pub use shadow::ShadowFlushReport;
pub use store::FamilyStore;

fn node_label(n: &FamilyNode) -> &str {
    n.branch.as_deref().unwrap_or(&n.path)
}

fn living_children_error(
    doc: &FamilyDocument,
    target: &FamilyNode,
    children: &[&FamilyNode],
    default: &str,
) -> crate::WtError {
    let reparent_to = render::lineage(doc, target)
        .into_iter()
        .rev()
        .skip(1)
        .next()
        .map(node_label)
        .unwrap_or(default)
        .to_owned();
    let list = children
        .iter()
        .map(|c| format!("`{}`", node_label(c)))
        .collect::<Vec<_>>()
        .join(", ");
    crate::WtError::LivingChildren {
        target: node_label(target).to_owned(),
        children: list,
        reparent_to,
    }
}

fn invalid(message: impl Into<String>) -> crate::WtError {
    crate::WtError::InvalidInput {
        field: "worktree family".into(),
        reason: message.into(),
    }
}

fn now_ms() -> u64 {
    chrono::Utc::now()
        .timestamp_millis()
        .try_into()
        .unwrap_or_default()
}
