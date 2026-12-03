//! Read-only projections of evaluated change operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS");

mod diff;
pub use diff::{DiffFields, diff};

#[cfg(test)]
mod diff_cases;
