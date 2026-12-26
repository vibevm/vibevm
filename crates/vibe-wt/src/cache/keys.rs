#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use sha2::{Digest, Sha256};
use std::path::Path;

/// The independently bounded observation families.
/// ```
/// use vibe_wt::cache::Family;
/// assert_ne!(Family::CiStatus, Family::AheadBehind);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    MergeTreeConflicts,
    IsAncestor,
    HasAddedChanges,
    SameTree,
    AheadBehind,
    Diffstat,
    CiStatus,
    DiskUsage,
    PullRequest,
    Issue,
}
impl Family {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::MergeTreeConflicts => "merge-tree-conflicts",
            Self::IsAncestor => "is-ancestor",
            Self::HasAddedChanges => "has-added-changes",
            Self::SameTree => "same-tree",
            Self::AheadBehind => "ahead-behind",
            Self::Diffstat => "diffstat",
            Self::CiStatus => "ci-status",
            Self::DiskUsage => "disk-usage",
            Self::PullRequest => "pull-request",
            Self::Issue => "issue",
        }
    }
    pub(super) fn ages(self, bucket: u8) -> (u64, u64) {
        match self {
            Self::PullRequest | Self::Issue | Self::CiStatus => (60 - u64::from(bucket % 12), 600),
            Self::DiskUsage => (900, 86400),
            _ => (u64::MAX, u64::MAX),
        }
    }
}
pub(crate) fn digest(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    format!("{:x}", h.finalize())
}
// Callers pass canonical paths. Do not use lossy UTF-8 conversion for identity.
pub(crate) fn identity(common: &Path, tree: &Path) -> String {
    digest(&[
        b"statusline-v1",
        common.as_os_str().as_encoded_bytes(),
        tree.as_os_str().as_encoded_bytes(),
    ])
}
