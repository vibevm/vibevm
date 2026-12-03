//! Read-only projections of evaluated change operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS");

mod diff;
mod git_base;
mod questions;
mod report;
pub use diff::{DiffFields, diff};
pub use git_base::GitBases;
pub use questions::{OpenQuestion, QuestionMetadataError, open_questions};
pub use report::{ChangeReviewReport, ReviewError, ReviewOperation, review_change};

#[cfg(test)]
mod diff_cases;
#[cfg(test)]
mod question_cases;
