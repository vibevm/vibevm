//! Exclusive, collision-safe recovery refs for SHA-1 and SHA-256 repositories.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
pub(super) fn create(p: &Path, branch: &str, old: &str) -> WtResult<String> {
    crate::ops_journal::backup_refs::create_unified_backup_ref_in_checkout(p, branch, old)
}
