//! Ordered section snapshots for review, independent of the final document projection.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS");

use super::{FoldEvaluation, OperationOutcome};
use vibe_specdoc::doc::Section;

/// The target as observed on either side of one ordered operation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OperationView {
    pub before: Option<Section>,
    pub after: Option<Section>,
    /// Address of the physical parent at evaluation time, if addressable.
    pub old_parent: Option<String>,
}

impl FoldEvaluation {
    /// The operation's captured pivot; a refused operation has no after section.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS"
    )]
    pub fn operation_view(&self, id: &str) -> Option<std::borrow::Cow<'_, OperationView>> {
        use std::borrow::Cow;
        let (index, view) = self.views.get(id)?;
        let row = self.plan.operations.get(*index)?;
        if row.outcome == OperationOutcome::Refused && view.after.is_some() {
            // Step 7 can refuse a row after the fold captured its successful effect.
            Some(Cow::Owned(OperationView {
                before: view.before.clone(),
                after: None,
                old_parent: view.old_parent.clone(),
            }))
        } else {
            Some(Cow::Borrowed(view))
        }
    }
}
