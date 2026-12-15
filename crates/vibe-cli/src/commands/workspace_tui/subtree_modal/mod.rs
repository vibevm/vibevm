specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
pub(crate) mod exec;
mod input;
mod render;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_wiring;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubtreeModalKind {
    Copy,
    Move,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubtreeModalStrategy {
    AsIs,
    Accumulate,
    OwnWork,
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
    pub catch_up: bool,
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
    CatchUp,
}
pub(crate) struct SubtreeModalState {
    pub kind: SubtreeModalKind,
    pub by_place: bool,
    pub source_label: String,
    pub sample_branch_names: Vec<String>,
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
    pub catch_up: bool,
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
            sample_branch_names: vec![source_label.clone()],
            source_label,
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
            catch_up: false,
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
                CatchUp,
            ],
        }
    }
    fn strategy_explanation(&self, strategy: SubtreeModalStrategy) -> String {
        match strategy {
            SubtreeModalStrategy::AsIs => format!(
                "History is kept as it is; the {} still builds on commits of {}",
                if self.kind == SubtreeModalKind::Copy { "copy" } else { "subtree" },
                self.source_label
            ),
            SubtreeModalStrategy::Accumulate =>
                "Work of the former parents is folded into the first commit; the subtree no longer depends on them. Files stay byte-identical.".into(),
            SubtreeModalStrategy::OwnWork =>
                "Replays only this subtree's own commits onto the target.".into(),
        }
    }
    fn cannot_confirm(&self) -> Option<&str> {
        self.blocked_reason.as_deref().or_else(|| {
            if self.kind == SubtreeModalKind::Move
                && self.catch_up
                && self.strategy == SubtreeModalStrategy::Accumulate
            {
                Some("Catch up cannot be combined with Accumulate")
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

fn counted(n: usize, singular: &str, plural: &str) -> String {
    format!("{n} {}", if n == 1 { singular } else { plural })
}
