//! Interactive replay: only conflicts and edit stops materialize intermediate objects.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{session_store::*, *};
use crate::git_client::{ConflictOpKind, ConflictSet};
use RebaseAction::*;
use RebasePhase::*;
/// Operation applied to one source commit.
/// ```
/// use vibe_wt::replay_core::RebaseAction::Pick;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebaseAction {
    Pick,
    Reword,
    Squash,
    Fixup,
    Edit,
    Drop,
}
/// A source and its optional replacement message.
/// ```
/// use vibe_wt::replay_core::RebaseStep;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStep {
    pub oid: String,
    pub action: RebaseAction,
    pub new_message: Option<String>,
}
/// Ordered steps, destination and explicit publication consent.
/// ```
/// use vibe_wt::replay_core::RebasePlan;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebasePlan {
    pub onto_oid: String,
    pub steps: Vec<RebaseStep>,
    pub allow_pushed: bool,
}
/// Source and predicted subject in replay order.
/// ```
/// use vibe_wt::replay_core::RebasePreviewStep;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebasePreviewStep {
    pub source_oid: String,
    pub action: RebaseAction,
    pub subject: String,
    pub resulting_subject: Option<String>,
    pub drops_commit: bool,
}
/// Canonical inputs and observed safety constraints.
/// ```
/// use vibe_wt::replay_core::RebasePreview;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebasePreview {
    pub branch: String,
    pub onto_oid: String,
    pub before_oid: String,
    pub steps: Vec<RebasePreviewStep>,
    pub safety: RewriteSafetyReport,
}
/// Durable replay boundary.
/// ```
/// use vibe_wt::replay_core::RebasePhase::Preparing;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebasePhase {
    Preparing,
    Running,
    MaterializingConflict,
    HaltedConflict,
    ResolvingConflict,
    MaterializingEdit,
    HaltedEdit,
    Finalizing,
    RestoringShelf,
    Aborting,
    AbortRestoringShelf,
}
/// Exact intended resolution, stored before changing detached HEAD.
/// ```
/// use vibe_wt::replay_core::PendingResolution;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingResolution {
    pub step_index: usize,
    pub action: RebaseAction,
    pub expected_tree: String,
    pub expected_parents: Vec<String>,
    pub message: String,
    pub author_name: String,
    pub author_email: String,
    pub author_date: String,
}
/// Durable public replay cursor.
/// ```
/// use vibe_wt::replay_core::InteractiveRebaseState;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractiveRebaseState {
    pub schema: u32,
    pub op_id: String,
    pub branch: String,
    pub worktree_path: PathBuf,
    pub onto_oid: String,
    pub before_oid: String,
    pub current_oid: String,
    pub backup_ref: String,
    pub allow_pushed: bool,
    pub shelf_id: Option<String>,
    pub captured_untracked: Vec<String>,
    pub shelf_restored: bool,
    pub affected_oids: Vec<String>,
    pub steps: Vec<RebaseStep>,
    pub next_index: usize,
    pub phase: RebasePhase,
    pub conflicted_paths: Vec<String>,
    pub pending_resolution: Option<PendingResolution>,
    pub last_message: Option<String>,
    /// Optional undo text for a shortcut.
    /// ```
    /// let _ = |s: vibe_wt::replay_core::InteractiveRebaseState| s.summary;
    /// ```
    #[serde(default)]
    pub summary: Option<String>,
    /// Remote refs observed before replay.
    /// ```
    /// let _ = |s: vibe_wt::replay_core::InteractiveRebaseState| s.pushed_refs;
    /// ```
    #[serde(default)]
    pub pushed_refs: Vec<String>,
    pub child_branches: Vec<String>,
}
/// Publication receipt or an intentional stop.
/// ```
/// use vibe_wt::replay_core::RebaseOutcome;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebaseOutcome {
    Completed {
        op_id: String,
        before_oid: String,
        after_oid: String,
        backup_ref: String,
        aligned_children: Vec<String>,
        #[serde(default)]
        branch: String,
        #[serde(default)]
        pushed_refs: Vec<String>,
        #[serde(default)]
        input_commits: usize,
        #[serde(default)]
        output_commits: usize,
        #[serde(default)]
        dropped_commits: usize,
        #[serde(default)]
        reword_subject: Option<String>,
        #[serde(default)]
        reword_source_oid: Option<String>,
    },
    HaltedConflict {
        #[serde(default)]
        conflict_paths: Vec<String>,
        op_id: String,
        step_index: usize,
        commit_oid: String,
        #[serde(default)]
        total_steps: usize,
        #[serde(default)]
        step_subject: String,
        worktree_path: PathBuf,
        backup_ref: String,
    },
    HaltedEdit {
        op_id: String,
        step_index: usize,
        commit_oid: String,
        #[serde(default)]
        total_steps: usize,
        #[serde(default)]
        step_subject: String,
        new_oid: String,
        worktree_path: PathBuf,
        backup_ref: String,
    },
}
/// Validate without creating a session, audit record or lock.
/// ```
/// let _preview = vibe_wt::replay_core::preview_interactive_rebase;
/// ```
pub fn preview_interactive_rebase(path: &Path, plan: &RebasePlan) -> WtResult<RebasePreview> {
    without_preview_writes(|| preview(&RepoContext::discover(path)?, plan, false))
}
fn preview(r: &RepoContext, plan: &RebasePlan, live: bool) -> WtResult<RebasePreview> {
    let p = root(r)?;
    let onto_oid = oid(p, &plan.onto_oid)?;
    let safety = inspect_branch_rewrite_safety(r, p, None, None, &onto_oid, None, live)?;
    let branch = safety
        .current_branch
        .clone()
        .ok_or_else(|| bad("attached branch required"))?;
    require(!plan.steps.is_empty(), "empty plan")?;
    let mut steps = vec![];
    let mut previous = None;
    for step in &plan.steps {
        let source_oid = oid(p, &step.oid)?;
        let m = read_commit_meta(r, &source_oid)?;
        require(m.parents.len() <= 1, "merge commit not supported")?;
        let result = match step.action {
            Drop => None,
            Fixup | Squash => Some(
                previous
                    .clone()
                    .ok_or_else(|| bad("fold without previous commit"))?,
            ),
            Reword => Some(
                step.new_message
                    .as_deref()
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .ok_or_else(|| bad("blank reword"))?
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .into(),
            ),
            _ => Some(m.subject.clone()),
        };
        if result.is_some() {
            previous = result.clone();
        }
        steps.push(RebasePreviewStep {
            source_oid,
            subject: m.subject,
            resulting_subject: result,
            action: step.action.clone(),
            drops_commit: step.action == Drop,
        });
    }
    Ok(RebasePreview {
        branch,
        onto_oid,
        before_oid: safety.head_oid.clone(),
        steps,
        safety,
    })
}
pub(super) fn admit(report: &RewriteSafetyReport, allow: bool) -> WtResult<()> {
    require(
        report.sibling_conflict.is_none(),
        "sibling worktree conflict",
    )?;
    require(
        allow || !report.needs_force_push,
        "published commits require explicit consent",
    )
}
/// Start under the common lock and checkout lease.
/// ```
/// let _start = vibe_wt::replay_core::start_interactive_rebase;
/// ```
pub fn start_interactive_rebase(path: &Path, plan: &RebasePlan) -> WtResult<RebaseOutcome> {
    start_interactive_rebase_with_summary(path, plan, None)
}
/// Start a replay with optional durable undo text.
/// ```
/// let _ = vibe_wt::replay_core::start_interactive_rebase_with_summary;
/// ```
pub fn start_interactive_rebase_with_summary(
    path: &Path,
    plan: &RebasePlan,
    summary: Option<String>,
) -> WtResult<RebaseOutcome> {
    live(path, |r, p, existing| {
        require(
            existing.is_none()
                && crate::ops_journal::read_own_session(&r.git_common_dir)?.is_none(),
            "active replay session",
        )?;
        idle(r, p)?;
        let v = without_preview_writes(|| preview(r, plan, true))?;
        admit(&v.safety, plan.allow_pushed)?;
        let mut steps = plan.steps.clone();
        for (step, x) in steps.iter_mut().zip(v.steps) {
            step.oid = x.source_oid;
        }
        let s = InteractiveRebaseState {
            schema: 1,
            op_id: crate::ops_journal::next_op_id(),
            branch: v.branch,
            worktree_path: p.into(),
            current_oid: v.onto_oid.clone(),
            onto_oid: v.onto_oid,
            before_oid: v.before_oid,
            backup_ref: String::new(),
            allow_pushed: plan.allow_pushed,
            shelf_id: None,
            captured_untracked: vec![],
            shelf_restored: false,
            affected_oids: v.safety.affected_oids,
            steps,
            next_index: 0,
            phase: Preparing,
            conflicted_paths: vec![],
            pending_resolution: None,
            last_message: None,
            summary,
            pushed_refs: v.safety.pushed_refs,
            child_branches: v
                .safety
                .child_branches
                .into_iter()
                .map(|b| b.branch)
                .collect(),
        };
        drive(r, Session::begin(r, s)?, false)
    })
}
/// Read the shared cursor without acquiring a mutation lease.
/// ```
/// let _read = vibe_wt::replay_core::read_interactive_rebase_state;
/// ```
pub fn read_interactive_rebase_state(path: &Path) -> WtResult<Option<InteractiveRebaseState>> {
    without_preview_writes(|| {
        Ok(load(&RepoContext::discover(path)?.git_common_dir)?.map(|x| x.state))
    })
}
/// Accept an edit or staged resolution and resume replay.
/// ```
/// let _resume = vibe_wt::replay_core::continue_interactive_rebase;
/// ```
pub fn continue_interactive_rebase(path: &Path) -> WtResult<RebaseOutcome> {
    live(path, |r, _, x| drive(r, active(x)?, true))
}
/// Cancel before publication and restore captured changes.
/// ```
/// let _abort = vibe_wt::replay_core::abort_interactive_rebase;
/// ```
pub fn abort_interactive_rebase(path: &Path) -> WtResult<()> {
    live(path, |r, _, x| active(x)?.abort(r))
}
/// Retry interrupted boundaries without implicitly accepting user stops.
/// ```
/// let _recover = vibe_wt::replay_core::recover_interactive_rebase;
/// ```
pub fn recover_interactive_rebase(path: &Path) -> WtResult<Option<RebaseOutcome>> {
    live(path, |r, _, x| match x {
        None => Ok(None),
        Some(mut x) if matches!(x.state.phase, Aborting | AbortRestoringShelf) => {
            x.abort(r)?;
            Ok(None)
        }
        Some(x) => drive(r, x, false).map(Some),
    })
}
fn drive(r: &RepoContext, mut x: Session, mut resume: bool) -> WtResult<RebaseOutcome> {
    loop {
        let s = &x.state;
        let p = &s.worktree_path;
        match s.phase {
            Preparing => x.prepare(r)?,
            Running => {
                idle(r, p)?;
                clean(p)?;
                let head = oid(p, "HEAD")?;
                require(
                    match branch(p)? {
                        Some(b) => b == s.branch && head == s.before_oid,
                        None => Some(&head) == x.checkout.as_ref() || head == s.current_oid,
                    },
                    "checkout changed during replay",
                )?;
                if s.next_index == s.steps.len() {
                    x.phase(r, Finalizing)?;
                    continue;
                }
                let step = &s.steps[s.next_index];
                if step.action == Drop {
                    x.state.next_index += 1;
                    x.save(r)?;
                    continue;
                }
                let (msg, fold) = message(r, s, step)?;
                let result = if fold {
                    fold_commit_into_base_object_only(r, &s.current_oid, &step.oid, &msg)?
                } else {
                    replay_commit_object_only(r, &s.current_oid, &step.oid, Some(&msg))?
                };
                match result {
                    ReplayStepResult::Conflict => x.phase(r, MaterializingConflict)?,
                    ReplayStepResult::Committed { new_oid, .. } => {
                        advance(r, &mut x, new_oid, msg)?
                    }
                }
            }
            MaterializingConflict => {
                if ConflictSet::inspect(r, p)?.in_progress.is_none() {
                    x.detach(r)?;
                    let s = &x.state;
                    let p = &s.worktree_path;
                    let id = &s
                        .steps
                        .get(s.next_index)
                        .ok_or_else(|| bad("missing conflict step"))?
                        .oid;
                    unobstructed(p, id)?;
                    let out = r.git(p, &["-c", "commit.gpgSign=false", "cherry-pick", id])?;
                    require(out.status_code == Some(1), "expected cherry-pick conflict")?;
                }
                let set = owned(r, &x.state)?;
                require(!set.entries.is_empty(), "missing conflicted paths")?;
                x.state.conflicted_paths = set.entries.into_iter().map(|e| e.rel_path).collect();
                x.checkout = Some(x.state.current_oid.clone());
                x.phase(r, HaltedConflict)?;
            }
            HaltedConflict => {
                let set = owned(r, s)?;
                let i = s.next_index;
                let step = &s.steps[i];
                if !resume {
                    return Ok(RebaseOutcome::HaltedConflict {
                        op_id: s.op_id.clone(),
                        step_index: i,
                        total_steps: s.steps.len(),
                        step_subject: read_commit_meta(r, &s.steps[i].oid)?.subject,
                        conflict_paths: s.conflicted_paths.clone(),
                        commit_oid: step.oid.clone(),
                        worktree_path: p.clone(),
                        backup_ref: s.backup_ref.clone(),
                    });
                }
                require(set.entries.is_empty(), "resolve and stage conflicts")?;
                check_markers(r, s)?;
                let (message, fold) = message(r, s, step)?;
                let m = read_commit_meta(r, if fold { &s.current_oid } else { &step.oid })?;
                x.state.pending_resolution = Some(PendingResolution {
                    step_index: i,
                    action: step.action.clone(),
                    expected_tree: git(p, &["write-tree"])?,
                    expected_parents: if fold {
                        m.parents
                    } else {
                        vec![s.current_oid.clone()]
                    },
                    message,
                    author_name: m.author_name,
                    author_email: m.author_email,
                    author_date: m.author_date,
                });
                x.phase(r, ResolvingConflict)?;
            }
            ResolvingConflict => resolve(r, &mut x)?,
            MaterializingEdit => {
                x.detach(r)?;
                x.phase(r, HaltedEdit)?;
            }
            HaltedEdit => {
                idle(r, p)?;
                require(branch(p)?.is_none(), "expected detached edit")?;
                let head = oid(p, "HEAD")?;
                let m = read_commit_meta(r, &head)?;
                require(
                    m.parents == read_commit_meta(r, &s.current_oid)?.parents,
                    "edit changed lineage",
                )?;
                let i = s
                    .next_index
                    .checked_sub(1)
                    .ok_or_else(|| bad("invalid edit cursor"))?;
                if !resume {
                    return Ok(RebaseOutcome::HaltedEdit {
                        op_id: s.op_id.clone(),
                        step_index: i,
                        total_steps: s.steps.len(),
                        step_subject: read_commit_meta(r, &s.steps[i].oid)?.subject,
                        commit_oid: s.steps[i].oid.clone(),
                        new_oid: head,
                        worktree_path: p.clone(),
                        backup_ref: s.backup_ref.clone(),
                    });
                }
                clean(p)?;
                x.checkout = Some(head.clone());
                x.state.current_oid = head;
                x.state.last_message = Some(m.message);
                x.phase(r, Running)?;
            }
            Finalizing | RestoringShelf => return x.finish(r),
            Aborting | AbortRestoringShelf => return Err(bad("abort pending; run recover")),
        }
        resume = false;
    }
}
fn advance(r: &RepoContext, x: &mut Session, id: String, msg: String) -> WtResult<()> {
    let s = &mut x.state;
    let edit = s.steps[s.next_index].action == Edit;
    s.current_oid = id;
    s.last_message = Some(msg);
    s.next_index += 1;
    s.conflicted_paths.clear();
    s.pending_resolution = None;
    x.phase(r, if edit { MaterializingEdit } else { Running })
}
fn message(
    r: &RepoContext,
    s: &InteractiveRebaseState,
    step: &RebaseStep,
) -> WtResult<(String, bool)> {
    let src = read_commit_meta(r, &step.oid)?.message;
    let prev = s.last_message.as_deref().unwrap_or_default();
    Ok(match step.action {
        Reword => (
            step.new_message
                .clone()
                .ok_or_else(|| bad("missing message"))?,
            false,
        ),
        Squash => (format!("{prev}\n\n{src}"), true),
        Fixup => (prev.to_owned(), true),
        _ => (src, false),
    })
}
pub(super) fn owned(r: &RepoContext, s: &InteractiveRebaseState) -> WtResult<ConflictSet> {
    let p = &s.worktree_path;
    let set = ConflictSet::inspect(r, p)?;
    require(
        set.in_progress == Some(ConflictOpKind::CherryPick)
            && set.other_in_progress_op.is_none()
            && branch(p)?.is_none()
            && oid(p, "HEAD")? == s.current_oid
            && oid(p, "CHERRY_PICK_HEAD")?
                == s.steps
                    .get(s.next_index)
                    .ok_or_else(|| bad("missing step"))?
                    .oid,
        "foreign operation or changed HEAD",
    )?;
    Ok(set)
}
fn resolve(r: &RepoContext, x: &mut Session) -> WtResult<()> {
    let s = &x.state;
    let p = &s.worktree_path;
    let q = s
        .pending_resolution
        .as_ref()
        .ok_or_else(|| bad("missing resolution"))?;
    require(
        branch(p)?.is_none()
            && q.step_index == s.next_index
            && s.steps
                .get(s.next_index)
                .is_some_and(|step| step.action == q.action),
        "resolution drift",
    )?;
    let id = if ConflictSet::inspect(r, p)?.in_progress.is_some() {
        require(
            owned(r, s)?.entries.is_empty()
                && git(p, &["write-tree"])? == q.expected_tree
                && git(p, &["diff", "--name-only", "-z"])?.is_empty(),
            "resolution changed",
        )?;
        unobstructed(p, &q.expected_tree)?;
        let id = commit(
            r,
            &q.expected_tree,
            &q.expected_parents,
            &q.message,
            &q.author_name,
            &q.author_email,
            &q.author_date,
        )?;
        git(p, &["reset", "--hard", &id])?;
        id
    } else {
        idle(r, p)?;
        clean(p)?;
        let id = oid(p, "HEAD")?;
        let m = read_commit_meta(r, &id)?;
        require(
            git(p, &["rev-parse", "HEAD^{tree}"])? == q.expected_tree
                && m.parents == q.expected_parents
                && m.message == q.message
                && m.author_name == q.author_name
                && m.author_email == q.author_email
                && m.author_date == q.author_date,
            "unexpected resolution commit",
        )?;
        id
    };
    x.checkout = Some(id.clone());
    let msg = q.message.clone();
    advance(r, x, id, msg)
}
