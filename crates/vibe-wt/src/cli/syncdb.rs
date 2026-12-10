//! Explicit family inventory recovery and synchronous shadow publication.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use crate::{
    RepoContext, WtError, WtResult,
    display::DisplayPolicy,
    family::{self, FamilyStore, PendingPhase, ProjectionStatus},
};
use std::path::Path;

/// Reconcile the family database and refresh its read-only projection.
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::{SyncDbArgs, WtCli, WtCommand};
/// let cli = WtCli::try_parse_from(["vwt", "syncdb", "--json"])?;
/// assert!(matches!(cli.command, WtCommand::Syncdb(SyncDbArgs {})));
/// # Ok::<(), clap::Error>(())
/// ```
#[derive(Clone, Debug, clap::Args)]
pub struct SyncDbArgs {}

pub(super) fn run(cwd: &Path, policy: DisplayPolicy) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let store = FamilyStore::new(&repo.git_common_dir);
    let init = family::ensure_initialized(&repo.git_common_dir)?;
    let doc = family::reconcile(&store)?;
    let flush = store.flush_shadow()?;
    let (ok, status) = match flush.projection_status {
        ProjectionStatus::Published => (true, "published"),
        ProjectionStatus::Conflict => (false, "conflict"),
        ProjectionStatus::Stale => (false, "stale"),
        ProjectionStatus::InvalidDestination => (false, "invalid_destination"),
        ProjectionStatus::Failed => (false, "failed"),
    };
    let error = (!ok).then(|| format!("shadow publication: {status}"));
    if policy == DisplayPolicy::Json {
        let partial: Vec<_> = doc
            .pending
            .iter()
            .filter(|(_, op)| op.phase == PendingPhase::Partial)
            .map(|(id, _)| id)
            .collect();
        let report = serde_json::json!({"ok": ok, "db_path":store.db_path(), "shadow_path":store.shadow_path(),
            "initialized":init.initialized, "migrated":init.migrated, "revision_before":init.revision,
            "revision_after":doc.revision, "changed":doc.revision != init.revision, "nodes":doc.nodes.len(),
            "pending":doc.pending.len(), "partial_op_ids":partial, "journal_mode":flush.journal_mode,
            "projection_status":status, "projection_revision":flush.projection_revision, "error":error});
        println!("{report}");
    } else if policy != DisplayPolicy::Quiet {
        println!(
            "Family revision {} -> {}; {} nodes, {} pending; shadow {status}",
            init.revision,
            doc.revision,
            doc.nodes.len(),
            doc.pending.len()
        );
    }
    if ok {
        Ok(())
    } else {
        Err(WtError::CommandExit {
            command: "vwt syncdb".into(),
            code: Some(1),
        })
    }
}
