//! Read-only projections of evaluated change operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS");

mod diff;
mod git_base;
mod questions;
mod render;
mod report;
pub use diff::{DiffFields, diff};
pub use git_base::GitBases;
pub use questions::{OpenQuestion, QuestionMetadataError, open_questions};
pub use render::{render_markdown, render_text};
pub use report::{ChangeReviewReport, ReviewError, ReviewOperation, review_change};

#[cfg(test)]
mod diff_cases;
#[cfg(test)]
mod question_cases;
#[cfg(test)]
mod render_cases;
