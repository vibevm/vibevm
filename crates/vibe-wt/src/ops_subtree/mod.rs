specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use serde::{Deserialize, Serialize};
mod accumulate;
mod selection;
pub use accumulate::*;
pub use selection::*;

/// Choose physical place lineage or logical branch lineage.
/// ```
/// use vibe_wt::ops_subtree::SubtreeBy;
/// assert_ne!(SubtreeBy::Place, SubtreeBy::Branch);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtreeBy {
    /// Include descendant places and their resident branches.
    Place,
    /// Include descendant logical branches.
    Branch,
}
/// Preserve ancestry or accumulate cut-off ancestry into bridge commits.
/// ```
/// use vibe_wt::ops_subtree::SubtreeStrategy;
/// assert_ne!(SubtreeStrategy::AsIs, SubtreeStrategy::Accumulate);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtreeStrategy {
    /// Retain the existing commit graph.
    AsIs,
    /// Rewrite owned history with accumulated entry points.
    Accumulate,
}
