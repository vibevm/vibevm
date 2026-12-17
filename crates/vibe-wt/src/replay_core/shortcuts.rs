//! Translate selected commits into complete first-parent replay plans.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

/// A read-only rewrite preview or the result of driving a durable session.
/// ```
/// use vibe_wt::replay_core::RewritePlanOutcome::{Preview, Executed};
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RewritePlanOutcome {
    Preview(RebasePreview),
    Executed(RebaseOutcome),
}

#[derive(Clone, Copy)]
enum Change<'a> {
    Reword(&'a str),
    Squash(Option<&'a str>),
    Drop,
}

fn build_linear_plan_from_commit(
    repo: &RepoContext,
    root: &Path,
    targets: &[String],
    change: Change<'_>,
    allow_pushed: bool,
) -> WtResult<RebasePlan> {
    require(branch(root)?.is_some(), "attached branch required")?;
    require(!targets.is_empty(), "expected at least one commit")?;
    let mut remaining = BTreeSet::new();
    for target in targets {
        require(remaining.insert(oid(root, target)?), "duplicate commit")?;
    }
    let mut cursor = oid(root, "HEAD")?;
    let mut steps = Vec::new();
    while !remaining.is_empty() {
        let meta = read_commit_meta(repo, &cursor)?;
        require(meta.parents.len() <= 1, "merge in rewrite range")?;
        let parent =
            meta.parents.into_iter().next().ok_or_else(|| {
                bad("expected a non-root commit on the first-parent history of HEAD")
            })?;
        let selected = remaining.remove(&cursor);
        let (action, message) = match (&change, selected) {
            (_, false) => (RebaseAction::Pick, None),
            (Change::Drop, true) => (RebaseAction::Drop, None),
            (Change::Reword(msg), true) => (RebaseAction::Reword, Some(*msg)),
            (Change::Squash(msg), true) if remaining.is_empty() => match msg {
                Some(m) => (RebaseAction::Reword, Some(*m)),
                None => (RebaseAction::Pick, None),
            },
            (Change::Squash(Some(_)), true) => (RebaseAction::Fixup, None),
            (Change::Squash(None), true) => (RebaseAction::Squash, None),
        };
        steps.push(RebaseStep {
            oid: cursor,
            action,
            new_message: message.map(str::to_owned),
        });
        cursor = parent;
    }
    steps.reverse();
    if matches!(change, Change::Squash(_)) {
        require(targets.len() >= 2, "squash requires at least two commits")?;
        require(
            steps[1..targets.len()]
                .iter()
                .all(|s| matches!(s.action, RebaseAction::Squash | RebaseAction::Fixup)),
            "squash requires contiguous commits",
        )?;
    }
    Ok(RebasePlan {
        onto_oid: cursor,
        steps,
        allow_pushed,
    })
}

fn rewrite(
    path: &Path,
    targets: &[String],
    change: Change<'_>,
    allow: bool,
    dry: bool,
) -> WtResult<RewritePlanOutcome> {
    let run = || {
        let repo = RepoContext::discover(path)?;
        let root = session_store::root(&repo)?;
        let plan = build_linear_plan_from_commit(&repo, root, targets, change, allow)?;
        if dry {
            preview_interactive_rebase(root, &plan).map(RewritePlanOutcome::Preview)
        } else {
            let branch = branch(root)?.ok_or_else(|| bad("attached branch required"))?;
            let first = &plan.steps[0].oid[..7];
            let count = targets.len();
            let summary = match change {
                Change::Reword(_) => format!("reword of {first}"),
                Change::Squash(_) => format!("squash of {count} commits on {branch}"),
                Change::Drop if count == 1 => format!("drop of {first} on {branch}"),
                Change::Drop => format!("drop of {count} commits on {branch}"),
            };
            start_interactive_rebase_with_summary(root, &plan, Some(summary))
                .map(RewritePlanOutcome::Executed)
        }
    };
    if dry {
        without_preview_writes(run)
    } else {
        run()
    }
}

/// Rewrite one non-root commit message and replay its descendants.
/// ```
/// use vibe_wt::replay_core::reword_commit;
/// assert!(reword_commit(".".as_ref(), "HEAD", " ", false, true).is_err());
/// ```
pub fn reword_commit(
    worktree_root: &Path,
    commit_oid: &str,
    new_message: &str,
    allow_pushed: bool,
    dry_run: bool,
) -> WtResult<RewritePlanOutcome> {
    require(!new_message.trim().is_empty(), "blank reword")?;
    rewrite(
        worktree_root,
        &[commit_oid.to_owned()],
        Change::Reword(new_message),
        allow_pushed,
        dry_run,
    )
}

/// Combine a contiguous range in chronological order, optionally replacing its message.
/// ```
/// let _squash = vibe_wt::replay_core::squash_commits;
/// ```
pub fn squash_commits(
    worktree_root: &Path,
    commit_oids: &[String],
    message: Option<&str>,
    allow_pushed: bool,
    dry_run: bool,
) -> WtResult<RewritePlanOutcome> {
    rewrite(
        worktree_root,
        commit_oids,
        Change::Squash(message),
        allow_pushed,
        dry_run,
    )
}

/// Remove only the selected commits, retaining intervening commits and descendants.
/// ```
/// let _drop = vibe_wt::replay_core::drop_commits;
/// ```
pub fn drop_commits(
    worktree_root: &Path,
    commit_oids: &[String],
    allow_pushed: bool,
    dry_run: bool,
) -> WtResult<RewritePlanOutcome> {
    rewrite(
        worktree_root,
        commit_oids,
        Change::Drop,
        allow_pushed,
        dry_run,
    )
}

pub(crate) fn pick_range(path: &Path, target: &str) -> WtResult<Vec<RebaseStep>> {
    let onto = oid(path, target)?;
    Ok(git(
        path,
        &[
            "rev-list",
            "--reverse",
            "--first-parent",
            &format!("{onto}..HEAD"),
        ],
    )?
    .lines()
    .map(|id| RebaseStep {
        oid: id.into(),
        action: RebaseAction::Pick,
        new_message: None,
    })
    .collect())
}
