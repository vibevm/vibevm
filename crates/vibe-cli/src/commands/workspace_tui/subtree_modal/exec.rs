specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::workspace_tui::branches::{BranchActionOutcome, BranchOverlay, BranchesState};
use ratatui_crossterm::crossterm::event::KeyEvent;
use std::path::Path;
use vibe_wt::{
    RepoContext, WtEnv,
    family::{BranchHome, FamilyStore, overlay_live_inventory},
    ops_subtree::*,
};

pub(crate) fn open_modal_for_place(
    repo_hint: &Path,
    place_selector: &str,
    kind: SubtreeModalKind,
) -> Result<SubtreeModalState, String> {
    open_modal(repo_hint, place_selector, kind, SubtreeBy::Place)
}

pub(crate) fn open_modal_for_branch(
    repo_hint: &Path,
    branch_name: &str,
    kind: SubtreeModalKind,
) -> Result<SubtreeModalState, String> {
    open_modal(repo_hint, branch_name, kind, SubtreeBy::Branch)
}

fn open_modal(
    repo_hint: &Path,
    selector: &str,
    kind: SubtreeModalKind,
    by: SubtreeBy,
) -> Result<SubtreeModalState, String> {
    vibe_wt::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(repo_hint)?;
        let doc = overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
        let default = repo.default_branch_with_offline(true)?.branch;
        let mut destinations: Vec<_> = doc
            .branches
            .keys()
            .filter_map(|r| r.strip_prefix("refs/heads/").map(str::to_owned))
            .collect();
        destinations.sort_by_key(|name| (name != &default, name.clone()));
        // Selection validates its destination. Find the first eligible local branch
        // before filtering the rest against the same physical and logical closure.
        let mut selection = None;
        let mut error = vibe_wt::WtError::InvalidInput {
            field: "subtree".into(),
            reason: "No available destination outside the subtree".into(),
        };
        for destination in &destinations {
            match resolve_subtree_selection(&repo, &doc, selector, by, destination, false) {
                Ok(s) => {
                    selection = Some(s);
                    break;
                }
                Err(e) => error = e,
            }
        }
        let selection = selection.ok_or(error)?;
        destinations.retain(|name| {
            let full_ref = format!("refs/heads/{name}");
            !selection.branches.iter().any(|b| b.full_ref == full_ref)
                && !matches!(&doc.branches[&full_ref].home,
                    BranchHome::Active { place_id } | BranchHome::Deferred { place_id }
                    if selection.places.iter().any(|p| &p.place_id == place_id))
        });
        let source_label = if by == SubtreeBy::Place {
            doc.places[&selection.root_id].label.clone()
        } else {
            selector
                .strip_prefix("refs/heads/")
                .unwrap_or(selector)
                .to_owned()
        };
        let mut modal = SubtreeModalState::new(kind, source_label, destinations);
        modal.by_place = by == SubtreeBy::Place;
        modal.sample_branch_names = selection.branches.iter().map(|b| b.name.clone()).collect();
        modal.place_count = selection.places.len();
        modal.branch_count = selection.branches.len();
        modal.external_dependents = selection
            .external_dependents
            .iter()
            .map(|b| b.name.clone())
            .collect();
        let leased: Vec<_> = selection
            .places
            .iter()
            .filter(|p| p.is_leased)
            .map(|p| p.place_id.clone())
            .collect();
        if kind == SubtreeModalKind::Move && !leased.is_empty() {
            modal.blocked_reason = Some(format!("Leased place: {}", leased.join(", ")));
        }
        let destination = &modal.destinations[0];
        match build_subtree_preview(&repo, &doc, &selection, destination, SubtreeStrategy::AsIs) {
            Ok(preview) => {
                modal.place_count = preview.place_count;
                modal.branch_count = preview.branch_count;
                modal.commit_count = preview.commit_count;
                modal.external_dependents = preview
                    .external_dependents
                    .iter()
                    .map(|b| b.name.clone())
                    .collect();
                modal.external_merges = preview
                    .external_merges
                    .iter()
                    .map(|e| {
                        format!(
                            "{} ← {}",
                            e.merge_commit_oid,
                            e.external_ref_hint
                                .as_deref()
                                .unwrap_or(&e.external_parent_oid)
                        )
                    })
                    .collect();
                modal.remote_notices = preview.remote_divergence_notices;
                if kind == SubtreeModalKind::Move && !preview.leased_places.is_empty() {
                    modal.blocked_reason = Some(format!(
                        "Leased place: {}",
                        preview.leased_places.join(", ")
                    ));
                }
                modal.drops_signatures = build_subtree_preview(
                    &repo,
                    &doc,
                    &selection,
                    destination,
                    SubtreeStrategy::Accumulate,
                )?
                .drops_commit_signatures;
            }
            Err(e) if e.to_string().contains(": provenance ") => {
                modal.blocked_reason = Some(e.to_string());
            }
            Err(e) => return Err(e),
        }
        Ok(modal)
    })
    .map_err(|e| e.to_string())
}

fn strategy(value: SubtreeModalStrategy) -> Result<SubtreeStrategy, String> {
    match value {
        SubtreeModalStrategy::AsIs => Ok(SubtreeStrategy::AsIs),
        SubtreeModalStrategy::Accumulate => Ok(SubtreeStrategy::Accumulate),
        SubtreeModalStrategy::OwnWork => Ok(SubtreeStrategy::Own),
    }
}
fn by(place: bool) -> SubtreeBy {
    if place {
        SubtreeBy::Place
    } else {
        SubtreeBy::Branch
    }
}
pub(crate) fn execute_copy(
    repo_hint: &Path,
    selector: &str,
    req: &SubtreeCopyModalRequest,
) -> Result<String, String> {
    let report = run_subtree_copy_own_outcome(
        repo_hint,
        &WtEnv::empty(),
        &SubtreeCopyOptions {
            selector: selector.into(),
            to: req.destination.clone(),
            by: by(req.by_place),
            strategy: strategy(req.strategy)?,
            name_template: req.name_template.clone(),
            create_worktrees: req.create_worktrees,
            with_uncommitted: req.with_uncommitted,
            all_living_branches: req.all_living_branches,
            include_dependents: false,
            run_hooks: req.run_hooks,
            dry_run: false,
        },
    )
    .map_err(|e| e.to_string())?;
    replay_notice(report, &req.source_label, &req.destination, "copy")
}
pub(crate) fn execute_move(
    repo_hint: &Path,
    selector: &str,
    req: &SubtreeMoveModalRequest,
) -> Result<String, String> {
    let report = run_subtree_move_with_catch_up(
        repo_hint,
        &WtEnv::empty(),
        &SubtreeCatchUpOptions {
            catch_up: req.catch_up,
            base: SubtreeMoveOptions {
                selector: selector.into(),
                to: req.destination.clone(),
                by: by(req.by_place),
                strategy: strategy(req.strategy)?,
                descendants_together: req.descendants_together,
                include_dependents: req.include_external_dependents,
                dry_run: false,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    replay_notice(report, &req.source_label, &req.destination, "move")
}

fn replay_notice(
    outcome: SubtreeReplayOutcome,
    source: &str,
    destination: &str,
    verb: &str,
) -> Result<String, String> {
    match outcome {
        SubtreeReplayOutcome::CopyCompleted(r) => Ok(format!(
            "Copied {source} ({}) into {destination}",
            counted(r.copied.len(), "branch", "branches")
        )),
        SubtreeReplayOutcome::Completed(r) => Ok(format!(
            "Moved {source} ({}) onto {destination}",
            counted(r.moved_branches.len(), "branch", "branches")
        )),
        SubtreeReplayOutcome::HaltedOnConflict(c) => Err(format!(
            "{} halted with {}; resolve conflicts and run vwt {verb} --continue, or vwt {verb} --abort",
            c.halted_branch,
            counted(c.conflicts.len(), "conflict", "conflicts")
        )),
    }
}

pub(crate) fn open_branch(
    state: &mut BranchesState,
    kind: SubtreeModalKind,
) -> BranchActionOutcome {
    let Some(node) = state.selected_node() else {
        return BranchActionOutcome::Handled;
    };
    let selector = node.name.clone();
    match open_modal_for_branch(&state.repo_root, &selector, kind) {
        Ok(modal) => {
            state.overlay = Some(BranchOverlay::Subtree {
                selector,
                modal: Box::new(modal),
            });
            BranchActionOutcome::Handled
        }
        Err(e) => BranchActionOutcome::Notice(e),
    }
}
pub(crate) fn branch_key(
    state: &mut BranchesState,
    selector: String,
    mut modal: Box<SubtreeModalState>,
    key: KeyEvent,
) -> BranchActionOutcome {
    let result = match modal.handle_key(key) {
        SubtreeModalAction::Continue => {
            state.overlay = Some(BranchOverlay::Subtree { selector, modal });
            return BranchActionOutcome::Handled;
        }
        SubtreeModalAction::Cancelled => return BranchActionOutcome::Handled,
        SubtreeModalAction::ConfirmCopy(req) => execute_copy(&state.repo_root, &selector, &req),
        SubtreeModalAction::ConfirmMove(req) => execute_move(&state.repo_root, &selector, &req),
    };
    match result {
        Ok(_) => {
            state.refresh_from_repo(&state.repo_root.clone());
            BranchActionOutcome::RefreshAll
        }
        Err(e) => {
            state.refresh_from_repo(&state.repo_root.clone());
            BranchActionOutcome::RefreshAllWithNotice(e)
        }
    }
}
