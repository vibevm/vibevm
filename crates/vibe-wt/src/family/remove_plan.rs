#![deny(unsafe_code)]
//! Immutable removal snapshots and preflight checks shared by every caller.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{reparent_hydrate::PinnedBorrowerLink, *};
use crate::{
    RemoveOptions, RepoContext, ResolvedConfig, WorktreeInfo, WtEnv, WtError, WtResult,
    borrow_guard::{SymlinkBorrower, find_incoming_symlink_borrowers},
    branch_oid,
    git::{canonicalize_with_parents as canon, integration::*},
    lock_guard::*,
    ops_remove::{RemovalControls, gates::*, unmerged::*},
};
use std::{
    collections::BTreeSet,
    io::IsTerminal,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) struct Item {
    pub(crate) node: FamilyNode,
    pub(crate) wt: WorktreeInfo,
    pub(crate) oid: Option<String>,
    pub(crate) depth: usize,
    pub(crate) effective_target: String,
    pub(crate) integration_check: Option<IntegrationCheck>,
    pub(crate) backup: bool,
    pub(crate) filtered: bool,
}
pub(crate) struct Plan {
    pub(crate) items: Vec<Item>,
    pub(crate) default: String,
    pub(crate) revision: u64,
    pub(crate) removing_paths: Vec<PathBuf>,
    pub(crate) reparent_pins: Vec<PinnedBorrowerLink>,
    pub(crate) holders: Vec<u32>,
    pub(crate) configured: Vec<String>,
}
impl Item {
    pub(crate) fn verify(&self, repo: &RepoContext, default: &str) -> WtResult<()> {
        let inv = inventory::read(&repo.git_common_dir)?;
        if !inv.get(&self.node.git_id).is_some_and(|w| {
            w.path == self.node.path && w.branch == self.node.branch && w.oid == self.oid
        }) {
            return Err(invalid(format!(
                "checkout identity changed for {}",
                self.node.id
            )));
        }
        if let Some(p) = &self.integration_check {
            let same = if p.branch == default {
                Some(branch_oid(repo, default)?) == p.source_oid
            } else {
                let live = check_branch_integration(repo, &p.branch, &self.effective_target)?;
                live.source_oid == p.source_oid
                    && live.target_ref == p.target_ref
                    && live.target_oid == p.target_oid
                    && live.commits_reachable() == p.commits_reachable()
            };
            if !same {
                return Err(invalid(
                    "source or integration target changed during removal",
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn notice(
        &self,
        repo: &RepoContext,
        opts: &RemoveOptions,
    ) -> WtResult<Option<UnmergedBranchNotice>> {
        match &self.integration_check {
            Some(p) if !opts.keep_branch => {
                notice(repo, p, &self.effective_target, opts.force_delete)
            }
            _ => Ok(None),
        }
    }
}
fn pairs(hits: &[SymlinkBorrower], target: &str) -> String {
    hits.iter()
        .map(|h| {
            format!(
                "{}:{} -> {target}:{}",
                h.borrower_branch
                    .clone()
                    .unwrap_or_else(|| h.borrower_worktree.display().to_string()),
                h.borrower_rel_path.display(),
                h.resolved_target
                    .strip_prefix(&h.donor_worktree)
                    .unwrap_or(&h.resolved_target)
                    .display()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
fn holders(
    repo: &RepoContext,
    path: &Path,
    admin: &Path,
    c: Option<RemovalControls>,
    confirm: bool,
    tty: bool,
) -> WtResult<Vec<u32>> {
    let ends = &[(path, admin)];
    let wait = c.map_or(Duration::ZERO, |c| c.wait);
    if !c.is_some_and(|c| c.kill_holders) {
        require(ends, wait, repo.lock_scope)?;
        return Ok(vec![]);
    }
    if !(confirm || tty && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()) {
        return Err(refused(
            path,
            "--kill-holders requires --confirm-kill in non-interactive mode (--yes never authorizes killing external processes)",
        ));
    }
    let r = inspect_scoped(ends, wait, repo.lock_scope)?;
    if !r.clear()
        && (r.coverage != Coverage::CompleteForProbe
            || !r.hard_blockers.is_empty()
            || r.holders.iter().any(|h| h.protected))
    {
        let detail = if !r.hard_blockers.is_empty() {
            r.hard_blockers.join("; ")
        } else if r.holders.iter().any(|h| h.protected) {
            "protected holder process present".to_owned()
        } else {
            format!("probe coverage {:?}", r.coverage)
        };
        return Err(refused(
            path,
            format!("cannot safely clear holders (manual release required: {detail})"),
        ));
    }
    Ok(r.holders.iter().map(|h| h.pid).collect())
}
fn removal_checkout<'a>(
    repo: &RepoContext,
    path: &Path,
    listed: Option<&'a WorktreeInfo>,
    branch: Option<&str>,
) -> WtResult<&'a WorktreeInfo> {
    match listed {
        Some(wt) if wt.branch.as_deref() == branch && path.is_dir() => return Ok(wt),
        // A broken admin backlink can hide the real checkout or leave Git
        // listing a prunable path whose branch the family cannot resolve.
        None if path.is_dir() => {
            verify_ownership_backlink(repo, path)?;
        }
        Some(wt) if wt.is_prunable && branch.is_none() && wt.branch.is_some() => {
            verify_ownership_backlink(repo, path)?;
        }
        _ => {}
    }
    Err(invalid("checkout disappeared or changed"))
}
impl Plan {
    pub(super) fn paths(&self) -> BTreeSet<PathBuf> {
        self.removing_paths
            .iter()
            .chain(self.reparent_pins.iter().map(|p| &p.borrower_worktree))
            .cloned()
            .collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_readonly(
        repo: &RepoContext,
        doc: &FamilyDocument,
        target: &WorktreeInfo,
        opts: &RemoveOptions,
        controls: Option<RemovalControls>,
        confirm_kill: bool,
        env: &WtEnv,
        cfg: &ResolvedConfig,
        held: &BTreeSet<PathBuf>,
        preview: bool,
    ) -> WtResult<Self> {
        debug_assert_eq!(preview, crate::git::audit::is_preview());
        if opts.recursive && opts.reparent {
            return Err(invalid("--recursive cannot be combined with --reparent"));
        }
        let default = repo.default_branch_with_offline(true)?.branch;
        let configured = collect_configured_hydrate_paths(cfg);
        let root = merge_target::at_path(doc, &target.path)?;
        let path = canon(&target.path);
        if root.git_id == "primary" || is_main_worktree(repo, &path) {
            return Err(WtError::SafetyGate {
                gate: "main-worktree".into(),
                path: target.path.clone(),
                reason: "cannot remove the primary/main repository worktree".into(),
            });
        }
        let children = render::children(doc, Some(&root.id));
        let mut order = vec![];
        let mut stack = vec![(root, 0, false)];
        while let Some((n, d, seen)) = stack.pop() {
            if seen {
                order.push((n, d, canon(Path::new(&n.path))))
            } else {
                stack.push((n, d, true));
                stack.extend(
                    render::children(doc, Some(&n.id))
                        .into_iter()
                        .rev()
                        .map(|c| (c, d + 1, false)),
                )
            }
        }
        let lease = |p: &Path| {
            if held.contains(p) {
                Ok(())
            } else {
                crate::lease::ensure_unleased_strict_readonly(
                    &repo.git_common_dir,
                    p,
                    "wait for the active agent to exit, or keep working in a sibling via `vibe agent <agent> +child`",
                )
            }
        };
        let mut reparent_pins = vec![];
        if !opts.recursive {
            let descendants: BTreeSet<_> = order
                .iter()
                .filter(|(_, d, _)| *d > 0)
                .map(|(_, _, p)| p)
                .collect();
            let (inside, outside): (Vec<_>, Vec<_>) =
                find_incoming_symlink_borrowers(repo, std::slice::from_ref(&path), &configured)?
                    .into_iter()
                    .partition(|h| descendants.contains(&h.borrower_worktree));
            let label = node_label(root);
            if !opts.reparent && !children.is_empty() {
                if let Some(h) = outside.first() {
                    let names = children
                        .iter()
                        .map(|c| node_label(c))
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(invalid(format!(
                        "cannot remove `{label}`: it has living children ({names}) — pass `--reparent` or `--recursive` — AND external symlink borrowing blocks removal ({}); run `vwt -C {} init --force` in the external borrower first",
                        pairs(&outside, label),
                        h.borrower_worktree.display()
                    )));
                }
                return Err(living_children_error(doc, root, &children, &default));
            }
            if let Some(h) = outside.first() {
                return Err(WtError::IncomingSymlinkBorrowers {
                    target: label.into(),
                    borrowers: pairs(&outside, label),
                    remedy: format!(
                        "run `vwt -C {} init --force` in the external borrower worktree to materialize its own copy",
                        h.borrower_worktree.display()
                    ),
                });
            }
            if opts.reparent {
                for bw in inside
                    .iter()
                    .map(|h| &h.borrower_worktree)
                    .collect::<BTreeSet<_>>()
                {
                    lease(bw)?
                }
                reparent_pins = reparent_hydrate::plan(repo, doc, root, inside, env)?;
            }
            order.retain(|(_, d, _)| *d == 0);
        }
        let removing_paths: Vec<_> = order.iter().map(|(_, _, p)| p.clone()).collect();
        let removing: BTreeSet<_> = removing_paths.iter().collect();
        let inv = inventory::read(&repo.git_common_dir)?;
        let wts = repo.list_worktrees()?;
        let bare = read_bare_head_branch_ref(repo)?;
        let mut blockers = vec![];
        let mut items = vec![];
        let mut pids = vec![];
        for &(n, depth, ref path) in &order {
            let gate = |name: &str, reason: String| WtError::SafetyGate {
                gate: name.into(),
                path: path.clone(),
                reason,
            };
            let mut block = |e: WtError| -> WtResult<()> {
                if !opts.recursive {
                    return Err(e);
                }
                blockers.push(format!("{} ({}): {e}", n.id, node_label(n)));
                Ok(())
            };
            let listed = wts.iter().find(|w| w.path == Path::new(&n.path));
            let wt = match removal_checkout(repo, path, listed, n.branch.as_deref()) {
                Ok(wt) => wt,
                Err(e) => {
                    block(e)?;
                    continue;
                }
            };
            if doc
                .pending
                .values()
                .any(|p| p.node_id == n.id || p.parent_id.as_ref() == Some(&n.id))
            {
                block(invalid("pending family operation"))?
            }
            if is_main_worktree(repo, path) {
                block(gate(
                    "main-worktree",
                    "cannot remove the primary/main repository worktree".into(),
                ))?
            }
            let admin = match verify_ownership_backlink(repo, path) {
                Ok(a) => {
                    if is_locked_on_disk(&a.wt_admin_dir) {
                        block(gate(
                            "locked",
                            "worktree is locked on disk; run `git worktree unlock` first".into(),
                        ))?
                    }
                    Some(a)
                }
                Err(e) => {
                    block(e)?;
                    None
                }
            };
            if let Some(nested) = find_nested_worktree(path, &wts) {
                block(gate(
                    "nested-worktree",
                    format!(
                        "worktree contains nested worktree `{}`; remove nested worktrees first",
                        nested.display()
                    ),
                ))?
            }
            let branch = n.branch.as_deref();
            if branch == Some(&default) && !opts.force_delete && !opts.keep_branch {
                block(gate(
                    "default-branch",
                    format!(
                        "worktree holds default branch `{default}`; pass `--keep-branch` or `-D`/`--force-delete`"
                    ),
                ))?
            }
            let mut backup = false;
            let filtered = match crate::git::worktree_has_active_clean_filter(path) {
                Ok(f) => f,
                Err(e) => {
                    block(e)?;
                    true
                }
            };
            if is_active_autoclean_for(path) {
                verify_pre_stage_autoclean(path)?;
            } else if preview && filtered {
                if !opts.force {
                    block(gate("external-filter","external git clean/process filters; pass --force to preview forced removal".into()))?
                }
                backup = true
            } else {
                match dirty_files_porcelain_z(repo, path) {
                    Err(e) => block(e)?,
                    Ok(d) if !d.is_empty() => {
                        if !opts.force {
                            block(WtError::DirtyWorktree {
                                path: path.clone(),
                                detail: d.into_iter().take(5).collect::<Vec<_>>().join(", "),
                            })?
                        }
                        backup = true
                    }
                    _ => (),
                }
            }
            if let Err(e) = lease(path) {
                block(e)?
            }
            if let Some(a) = admin.filter(|_| opts.recursive || controls.is_some()) {
                match holders(
                    repo,
                    path,
                    &a.wt_admin_dir,
                    controls,
                    confirm_kill,
                    opts.is_tty,
                ) {
                    Ok(v) => pids.extend(v),
                    Err(e) => block(e)?,
                }
            }
            let effective_target =
                resolve_remove_integration_target(repo, doc, path, None, &default);
            let proof = |b: &str| -> WtResult<Option<IntegrationCheck>> {
                crate::git::validate_branch_name(b)?;
                if b != default {
                    let mut proof = check_branch_integration(repo, b, &effective_target)?;
                    // This plan proves deletion eligibility. Content equivalence
                    // must not advertise deletion in read-only previews either.
                    if !proof.commits_reachable() {
                        proof.reason = None;
                    }
                    return Ok(Some(proof));
                }
                if opts.keep_branch || !opts.force_delete {
                    return Ok(None);
                }
                let tip = branch_oid(repo, b)?;
                Ok(Some(IntegrationCheck {
                    branch: b.into(),
                    source_oid: Some(tip.clone()),
                    target_ref: format!("refs/heads/{b}"),
                    target_oid: tip,
                    reason: None,
                }))
            };
            let integration_check = match branch.map(proof).transpose() {
                Ok(p) => p.flatten(),
                Err(e) => {
                    block(e)?;
                    None
                }
            };
            if let Some(p) = integration_check
                .as_ref()
                .filter(|p| !opts.keep_branch && (opts.force_delete || p.commits_reachable()))
            {
                let b = &p.branch;
                backup |= !p.commits_reachable();
                if wts
                    .iter()
                    .any(|w| w.branch.as_ref() == Some(b) && !removing.contains(&canon(&w.path)))
                    || order
                        .iter()
                        .any(|(other, _, _)| other.id != n.id && other.branch.as_ref() == Some(b))
                {
                    block(gate(
                        "branch-delete",
                        format!(
                            "cannot delete branch `{b}`: checked out in another worktree; pass `--keep-branch`"
                        ),
                    ))?
                }
                if bare.as_deref() == Some(&format!("refs/heads/{b}")) {
                    block(gate(
                        "branch-delete",
                        format!(
                            "cannot delete branch `{b}`: bare repository HEAD points to it; pass `--keep-branch` or repoint bare HEAD first"
                        ),
                    ))?
                }
            }
            items.push(Item {
                wt: wt.clone(),
                node: n.clone(),
                depth,
                oid: inv.get(&n.git_id).and_then(|w| w.oid.clone()),
                effective_target,
                integration_check,
                filtered,
                backup,
            })
        }
        if opts.recursive {
            for h in find_incoming_symlink_borrowers(repo, &removing_paths, &configured)? {
                if !removing.contains(&h.borrower_worktree) {
                    blockers.push(format!(
                        "external symlink borrower {}: run `vwt -C {} init --force` first",
                        pairs(std::slice::from_ref(&h), node_label(root)),
                        h.borrower_worktree.display()
                    ))
                }
            }
        }
        if !blockers.is_empty() {
            return Err(invalid(format!(
                "recursive preflight blocked ({}):\n  - {}",
                crate::display::count_noun(blockers.len(), "issue", "issues"),
                blockers.join("\n  - ")
            )));
        }
        Ok(Self {
            items,
            default,
            revision: doc.revision,
            removing_paths,
            reparent_pins,
            holders: pids,
            configured,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn removal_distinguishes_broken_backlink_from_checkout_drift() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .current_dir(root)
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{:?}", output);
        };
        git(&["init", "-b", "main"]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "--allow-empty",
            "-m",
            "initial",
        ]);
        git(&["worktree", "add", "-b", "topic", "linked"]);
        let repo = RepoContext::discover(root).unwrap();
        let path = canon(&root.join("linked"));
        let wts = repo.list_worktrees().unwrap();
        let listed = wts.iter().find(|w| w.path == path).unwrap();
        let drift = invalid("checkout disappeared or changed").to_string();
        let changed = removal_checkout(&repo, &path, Some(listed), Some("previous"));
        assert_eq!(changed.unwrap_err().to_string(), drift);
        let missing = removal_checkout(&repo, &root.join("missing"), None, Some("topic"));
        assert_eq!(missing.unwrap_err().to_string(), drift);
        let admin = verify_ownership_backlink(&repo, &path).unwrap();
        let wrong = root.join("wrong");
        fs::write(
            admin.wt_admin_dir.join("gitdir"),
            format!("{}/.git\n", wrong.display()),
        )
        .unwrap();
        let corrupt = repo.list_worktrees().unwrap();
        let prunable = corrupt.iter().find(|w| w.is_prunable).unwrap();
        assert!(matches!(
            removal_checkout(&repo, &prunable.path, Some(prunable), None),
            Err(WtError::SafetyGate { gate, .. }) if gate == "ownership-backlink"
        ));
        assert!(matches!(
            removal_checkout(&repo, &path, None, Some("topic")),
            Err(WtError::SafetyGate { gate, .. }) if gate == "ownership-backlink"
        ));
    }
}
