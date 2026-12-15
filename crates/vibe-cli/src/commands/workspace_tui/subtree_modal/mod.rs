#![allow(dead_code, reason = "Consumed by Wave 5B F5/F6 wiring")]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod input;
mod render;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubtreeModalKind {
    Copy,
    Move,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubtreeModalStrategy {
    AsIs,
    Accumulate,
    OwnWorkWave6,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SubtreeModalAction {
    Continue,
    Cancelled,
    ConfirmCopy(SubtreeCopyModalRequest),
    ConfirmMove(SubtreeMoveModalRequest),
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SubtreeCopyModalRequest {
    pub by_place: bool,
    pub source_label: String,
    pub destination: String,
    pub strategy: SubtreeModalStrategy,
    pub name_template: String,
    pub create_worktrees: bool,
    pub with_uncommitted: bool,
    pub all_living_branches: bool,
    pub run_hooks: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SubtreeMoveModalRequest {
    pub by_place: bool,
    pub source_label: String,
    pub destination: String,
    pub strategy: SubtreeModalStrategy,
    pub descendants_together: bool,
    pub include_external_dependents: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Destination,
    Strategy,
    NameTemplate,
    CreateWorktrees,
    WithUncommitted,
    AllLivingBranches,
    RunHooks,
    DescendantsTogether,
    ExternalDependents,
}
pub(crate) struct SubtreeModalState {
    pub kind: SubtreeModalKind,
    pub by_place: bool,
    pub source_label: String,
    pub source_path_crumb: String,
    pub place_count: usize,
    pub branch_count: usize,
    pub commit_count: usize,
    pub destinations: Vec<String>,
    pub dest_idx: usize,
    pub name_template: String,
    pub strategy: SubtreeModalStrategy,
    pub create_worktrees: bool,
    pub with_uncommitted: bool,
    pub all_living_branches: bool,
    pub run_hooks: bool,
    pub descendants_together: bool,
    pub include_external_dependents: bool,
    pub external_dependents: Vec<String>,
    pub external_merges: Vec<String>,
    pub remote_notices: Vec<String>,
    pub drops_signatures: bool,
    pub blocked_reason: Option<String>,
    focus: usize,
}
impl SubtreeModalState {
    pub(crate) fn new(
        kind: SubtreeModalKind,
        source_label: String,
        destinations: Vec<String>,
    ) -> Self {
        Self {
            kind,
            by_place: true,
            source_label,
            source_path_crumb: String::new(),
            place_count: 0,
            branch_count: 0,
            commit_count: 0,
            destinations,
            dest_idx: 0,
            name_template: if kind == SubtreeModalKind::Copy {
                "{name}-copy".into()
            } else {
                String::new()
            },
            strategy: SubtreeModalStrategy::AsIs,
            create_worktrees: false,
            with_uncommitted: false,
            all_living_branches: false,
            run_hooks: false,
            descendants_together: true,
            include_external_dependents: false,
            external_dependents: vec![],
            external_merges: vec![],
            remote_notices: vec![],
            drops_signatures: false,
            blocked_reason: None,
            focus: 0,
        }
    }
    fn fields(&self) -> &[Field] {
        use Field::*;
        match self.kind {
            SubtreeModalKind::Copy => &[
                Destination,
                Strategy,
                NameTemplate,
                CreateWorktrees,
                WithUncommitted,
                AllLivingBranches,
                RunHooks,
            ],
            SubtreeModalKind::Move => &[
                Destination,
                Strategy,
                DescendantsTogether,
                ExternalDependents,
            ],
        }
    }
    pub(crate) fn preview(&self) -> &'static str {
        match self.strategy {
            SubtreeModalStrategy::AsIs => {
                "History and folder files stay unchanged · no conflicts possible"
            }
            SubtreeModalStrategy::Accumulate => {
                "Ancestors' work folds into accumulated entry commits · folder files byte-identical · no conflicts possible · subtree becomes independent of old ancestors"
            }
            SubtreeModalStrategy::OwnWorkWave6 => "Own work · coming in Wave 6",
        }
    }
    fn cannot_confirm(&self) -> Option<&str> {
        self.blocked_reason.as_deref().or_else(|| {
            if self.strategy == SubtreeModalStrategy::OwnWorkWave6 {
                Some("Own work is coming in Wave 6")
            } else if self
                .destinations
                .get(self.dest_idx)
                .is_none_or(|s| s.trim().is_empty())
            {
                Some("Choose an available destination")
            } else if self.kind == SubtreeModalKind::Copy && self.name_template.trim().is_empty() {
                Some("Enter a name template")
            } else {
                None
            }
        })
    }
}
