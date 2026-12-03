//! Read-only projections of evaluated change operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS");

mod diff;
mod git_base;
pub use diff::{DiffFields, diff};
pub use git_base::GitBases;

#[cfg(test)]
mod diff_cases;
