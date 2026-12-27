//! Execute a preflighted family plan without holding the store lock over hooks or Git mutations.
#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{
    remove_plan::{Item, Plan},
    *,
};
use crate::{
    ApprovedHookPlan, RepoContext, ResolvedConfig, WorktreeInfo, WtEnv, WtResult,
    ops_remove::{RemovalControls, RemoveOptions, RemoveReport, remove_impl},
};
use crate::{git::canonicalize_with_parents, ops_remove::unmerged::*};
use std::{cell::RefCell, collections::BTreeSet, path::Path};

pub(crate) struct Guard<'a> {
    pub(crate) direct: bool,
    pub(crate) remaining_paths: Vec<std::path::PathBuf>,
    store: &'a FamilyStore,
    pub(crate) revision: u64,
    pub(crate) item: &'a Item,
    pub(crate) plan: &'a Plan,
    op: RefCell<Option<String>>,
}
impl Guard<'_> {
    pub(crate) fn reserve(&self, reparent: bool) -> WtResult<()> {
        let op = journal::reserve_remove_at(
            self.store,
            &self.item.node.id,
            reparent,
            Some(self.revision),
        )?;
        self.op.replace(Some(op.op_id));
        Ok(())
    }
    pub(crate) fn check(&self, repo: &RepoContext, label: &str) -> WtResult<()> {
        if self.store.read()?.revision != self.revision {
            return Err(invalid("family revision changed during removal"));
        }
        self.item.verify(repo, &self.plan.default)?;
        crate::borrow_guard::ensure_no_incoming_symlink_borrowers(
            repo,
            label,
            &self.plan.removing_paths,
            &self.plan.configured,
        )
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
    controls: Option<RemovalControls>,
    held: &Path,
    on_removed: Option<&crate::ops_remove::OnRemoved>,
) -> WtResult<RemoveReport> {
    run_with_options(
        repo,
        cwd,
        env,
        cfg,
        target,
        opts,
        approved,
        controls,
        RemovalPolicy {
            direct: false,
            purge_now: false,
            confirm_kill: false,
        },
        Some(held),
        None,
        on_removed,
    )
}
pub(crate) struct RemovalPolicy {
    pub(crate) direct: bool,
    pub(crate) purge_now: bool,
    pub(crate) confirm_kill: bool,
}
// Merge supplies only its purge preference, never permission to signal holders.
impl From<bool> for RemovalPolicy {
    fn from(purge_now: bool) -> Self {
        Self {
            direct: false,
            purge_now,
            confirm_kill: false,
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_with_options(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
    controls: Option<RemovalControls>,
    policy: impl Into<RemovalPolicy>,
    already_leased_path: Option<&Path>,
    preapproved: Option<&[crate::hooks::resources::ApprovedResourcePlan]>,
    on_removed: Option<&crate::ops_remove::OnRemoved>,
) -> WtResult<RemoveReport> {
    let RemovalPolicy {
        direct,
        purge_now,
        confirm_kill,
    } = policy.into();
    let store = FamilyStore::new(&repo.git_common_dir);

    let mut pre_env = env.clone();
    pre_env.offline = true;
    let mut guarded: BTreeSet<_> = already_leased_path
        .map(canonicalize_with_parents)
        .into_iter()
        .collect();
    let preliminary = crate::git::audit::without_preview_writes(|| {
        Plan::build_readonly(
            repo,
            &overlay_live_inventory(&store)?,
            target,
            opts,
            controls,
            confirm_kill,
            &pre_env,
            cfg,
            &guarded,
            true,
        )
    });
    use crate::ops_remove::prune_lifecycle as life;
    let pre = match preliminary {
        Ok(p) => p,
        Err(e) if opts.recursive => {
            return Err(life::combine_obstacles(repo, env, opts, &store, target, e));
        }
        Err(e) => return Err(e),
    };
    if direct {
        refuse_current_worktrees(cwd, &pre.removing_paths)?;
    }
    if let Some(h) = guarded.first()
        && pre.removing_paths.as_slice() != std::slice::from_ref(h)
    {
        return Err(invalid(
            "merge cleanup expected single already-leased source worktree",
        ));
    }
    #[cfg(test)]
    inject(0);
    let mut leases = vec![];
    for path in pre.paths() {
        if !guarded.contains(&path) {
            leases.push(crate::lease::acquire_mutation_lease_guard(
                &repo.git_common_dir,
                &path,
                "wait for the active agent to exit",
            )?);
            guarded.insert(path);
        }
    }
    ensure_initialized(&repo.git_common_dir)?;
    let doc = reconcile(&store)?;
    let plan = Plan::build_readonly(
        repo,
        &doc,
        target,
        opts,
        controls,
        confirm_kill,
        env,
        cfg,
        &guarded,
        false,
    )?;
    if direct {
        refuse_current_worktrees(cwd, &plan.removing_paths)?;
    }
    if pre.removing_paths != plan.removing_paths
        || !plan
            .items
            .iter()
            .map(|i| (&i.node.id, &i.wt.branch))
            .eq(pre.items.iter().map(|i| (&i.node.id, &i.wt.branch)))
        || plan.reparent_pins != pre.reparent_pins
        || !plan.paths().is_subset(&guarded)
    {
        return Err(invalid(
            "subtree membership or symlink borrowers changed during removal preflight; retry the command",
        ));
    }
    let owned;
    let plans = if let Some(p) = preapproved {
        p
    } else {
        owned = life::collect_subtree_resource_plans(repo, env, opts, &plan)?;
        &owned
    };
    let configs = life::validate_plans(repo, env, &plan, plans)?;
    let _backup_gc_guard =
        crate::ops_journal::writers::InFlightBackupScope::enter(&repo.git_common_dir)?;
    let paths = &plan.removing_paths;
    let mut summaries = vec![];
    let mut cancelled = Vec::new();
    let mut preserved = Vec::new();
    let mut revision = plan.revision;
    let mut removed = vec![];
    let mut last = None;
    for (i, item) in plan.items.iter().enumerate() {
        let id = &item.node.id;
        let mut physically_removed = false;
        let mut attempt = || -> WtResult<_> {
            if reconcile(&store)?.revision != revision {
                return Err(invalid("family revision drift"));
            }
            item.verify(repo, &plan.default)?;
            let guard = Guard {
                direct,
                remaining_paths: plan.items[i..]
                    .iter()
                    .map(|item| item.wt.path.clone())
                    .collect(),
                store: &store,
                revision,
                item,
                plan: &plan,
                op: RefCell::new(None),
            };
            let result = remove_impl(
                repo,
                cwd,
                env,
                &configs[i],
                &item.wt,
                opts,
                approved,
                controls,
                &plan.default,
                &item.effective_target,
                purge_now,
                confirm_kill,
                &guard,
                Some(&plans[i]),
                on_removed,
            );
            let Some(op) = guard.op.into_inner() else {
                return result;
            };
            if result.is_err() {
                let inv = inventory::read(&repo.git_common_dir)?;
                physically_removed = !inv.contains_key(&item.node.git_id);
                if physically_removed {
                    commit_remove(&store, &op)?
                } else if Path::new(&item.node.path).is_dir() {
                    cancel_pending(&store, &op)?
                } else {
                    mark_partial(&store, &op)?
                }
                return result;
            }
            physically_removed = true;
            commit_remove(&store, &op)?;
            result
        };
        match attempt() {
            Ok(mut report) => {
                let n = &item.node;
                let reparented_children = if opts.reparent {
                    render::children(&doc, Some(id))
                        .into_iter()
                        .map(|c| (c.id.clone(), n.parent_id.clone()))
                        .collect()
                } else {
                    vec![]
                };
                summaries.push(RemovedNodeSummary {
                    node_id: Some(id.clone()),
                    parent_id: n.parent_id.clone(),
                    reparented_children,
                    worktree_path: report.worktree_path.clone(),
                    branch: n.branch.clone(),
                    head_oid: item.oid.clone(),
                    branch_deleted: report.branch_deleted,
                    backup_ref: report.backup_ref.clone(),
                    unmerged_branch: report.unmerged_branch.clone(),
                    reclaimed_slot: report.reclaimed_slot,
                    trash_id: report.trash_id.clone(),
                    purged_immediately: report.purged_immediately,
                    retain_until_epoch_secs: report.retain_until_epoch_secs,
                    preserved_outside_git: report.preserved_outside_git.clone(),
                    created_from_oid: n.created_from_oid.clone(),
                    transfer_mode: Some(n.transfer_mode.clone()),
                });
                let label = |s: String| {
                    if paths.len() > 1 {
                        format!(
                            "{}:{s}",
                            paths[i].file_name().unwrap_or_default().to_string_lossy()
                        )
                    } else {
                        s
                    }
                };
                cancelled.extend(report.cancelled_hook_runs.drain(..).map(label));
                preserved.extend(report.preserved_outside_git.drain(..).map(label));
                removed.push(id.as_str());
                last = Some(report);
                revision += 2
            }
            Err(err) if opts.recursive => {
                if physically_removed {
                    removed.push(id)
                }
                let retained = if physically_removed { vec![] } else { vec![id] };
                let unattempted: Vec<_> = plan.items[i + 1..].iter().map(|n| &n.node.id).collect();
                return Err(invalid(format!(
                    "recursive removal stopped: {err}; removed={removed:?} retained={retained:?} unattempted={unattempted:?}"
                )));
            }
            Err(e) => return Err(e),
        }
    }
    let mut report = last.ok_or_else(|| invalid("empty removal plan"))?;
    report.cancelled_hook_runs = cancelled;
    report.preserved_outside_git = preserved;
    report.removed_nodes = summaries;
    (report.reparent_rehydrated, report.reparent_missing) =
        reparent_hydrate::notices(&plan.reparent_pins);
    if preapproved.is_none() {
        report.undo_id =
            crate::ops_journal::writers::record_remove_journal(&repo.git_common_dir, &report)?;
    }
    Ok(report)
}

#[cfg(test)]
thread_local! {static INJECT:RefCell<Option<Box<dyn Fn(u8)>>>=RefCell::new(None);}
#[cfg(test)]
pub(super) fn inject(phase: u8) {
    INJECT.with_borrow(|f| {
        if let Some(f) = f {
            f(phase)
        }
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::{
        reparent_hydrate::{Entry, Manifest, Rollback, payload},
        *,
    };
    use std::{fs, io::Write, os::unix::fs::symlink, path::PathBuf, process::Command};
    fn entry(path: PathBuf) -> Entry {
        let hold = tempfile::tempdir_in(path.parent().unwrap()).unwrap();
        let raw = PathBuf::from("old");
        symlink(&raw, hold.path().join("original")).unwrap();
        Entry {
            hold,
            path,
            raw,
            dir: true,
            installed: Manifest::new(),
        }
    }
    fn hook(f: impl Fn(u8) + 'static) {
        INJECT.with_borrow_mut(|cb| *cb = Some(Box::new(f)))
    }
    #[test]
    fn rollback_collision_partial_modified_late_writer_and_missing_parent() {
        for mode in 0..7 {
            let t = tempfile::tempdir().unwrap();
            let root = t.path();
            let p = root.join("shared_cache");
            let mut e = entry(p.clone());
            let hold = e.hold.path().to_owned();
            let q = hold.join("quarantine");
            let orig = hold.join("original");
            let src = root.join("stage");
            fs::create_dir(&src).unwrap();
            fs::write(src.join("a.txt"), "from-main").unwrap();
            hook(|_| {});
            let mut writer = None;
            if mode == 0 {
                fs::write(&p, "competing").unwrap();
                assert!(payload(&src, Some(&p), &mut e.installed).is_err());
                assert!(e.installed.is_empty())
            } else if mode == 1 {
                fs::write(src.join("b.txt"), "b").unwrap();
                let b = src.join("b.txt");
                hook(move |phase| {
                    if phase == 4 {
                        fs::remove_file(&b).unwrap()
                    }
                });
                assert!(payload(&src, Some(&p), &mut e.installed).is_err());
                assert_eq!(e.installed.len(), 2)
            } else {
                payload(&src, Some(&p), &mut e.installed).unwrap();
                match mode {
                    2 => {
                        writer = Some(
                            fs::OpenOptions::new()
                                .write(true)
                                .open(p.join("a.txt"))
                                .unwrap(),
                        )
                    }
                    3 => fs::write(p.join("a.txt"), "USER-EDIT").unwrap(),
                    4 => fs::write(p.join("precious.txt"), "extra").unwrap(),
                    5 => {
                        let dst = p.clone();
                        hook(move |phase| {
                            if phase == 3 {
                                fs::write(&dst, "competing").unwrap()
                            }
                        })
                    }
                    _ => (),
                }
            }
            let mut rb = Rollback(vec![e]);
            let mut lost = None;
            if mode == 6 {
                let parent = root.join("vanished");
                fs::create_dir(&parent).unwrap();
                let mut missing = entry(root.join("parent_only_cache"));
                missing.path = parent.join("parent_only_cache");
                lost = Some((missing.hold.path().join("original"), missing.path.clone()));
                rb.0.push(missing);
                fs::remove_dir(parent).unwrap()
            }
            let err = rb.rollback(invalid("injected")).to_string();
            assert!(err.contains(&hold.display().to_string()), "{err}");
            if let Some((slot, dst)) = lost {
                assert!(
                    slot.is_symlink()
                        && err.contains(&slot.display().to_string())
                        && err.contains(&dst.display().to_string())
                        && err.contains("os error 2"),
                    "{err}"
                )
            }
            if mode == 0 || mode == 5 {
                assert_eq!(fs::read_to_string(&p).unwrap(), "competing");
                assert!(orig.is_symlink());
                assert!(err.contains(&orig.display().to_string()));
                continue;
            }
            assert_eq!(fs::read_link(&p).unwrap(), Path::new("old"));
            assert!(q.join("a.txt").is_file());
            assert!(err.contains(&q.display().to_string()));
            if let Some(mut f) = writer {
                assert!(err.contains("quarantined installed payload"));
                f.write_all(b"LATE-HANDLE-WRITE").unwrap();
                assert_eq!(fs::read(q.join("a.txt")).unwrap(), b"LATE-HANDLE-WRITE")
            }
            if mode == 3 || mode == 4 {
                assert!(err.contains("modified after creation"));
                let (name, expected) = if mode == 3 {
                    ("a.txt", "USER-EDIT")
                } else {
                    ("precious.txt", "extra")
                };
                assert_eq!(fs::read_to_string(q.join(name)).unwrap(), expected)
            }
        }
    }
    #[test]
    fn between_phases_and_staging_boundary() {
        for mode in 0..3 {
            let t = tempfile::tempdir().unwrap();
            let p = t.path().canonicalize().unwrap().join("main");
            fs::create_dir(&p).unwrap();
            for args in [
                "init -qb main",
                "config user.name Test",
                "config user.email test@example.org",
                "commit --allow-empty -qm init",
            ] {
                assert!(
                    Command::new("git")
                        .current_dir(&p)
                        .args(args.split_whitespace())
                        .status()
                        .unwrap()
                        .success()
                )
            }
            fs::write(
                p.join(".git/info/exclude"),
                "shared_cache\nparent_only_cache\nextra\n.env.vwt\n",
            )
            .unwrap();
            let env = WtEnv::empty();
            let add = |cwd: &Path, name: &str| {
                crate::run_switch(
                    cwd,
                    &env,
                    &crate::SwitchOptions {
                        target: name.into(),
                        child: true,
                        create: true,
                        no_cd: true,
                        ..Default::default()
                    },
                )
                .unwrap()
                .target_path
            };
            let a = add(&p, "a");
            let k = add(&a, "kid");
            fs::create_dir(p.join("shared_cache")).unwrap();
            fs::write(p.join("shared_cache/file"), "new").unwrap();
            let names = ["shared_cache", "parent_only_cache"];
            for n in names {
                fs::create_dir(a.join(n)).unwrap();
                symlink(a.join(n), k.join(n)).unwrap()
            }
            let extra = k.join("extra");
            let src = a.join("shared_cache");
            let common = p.join(".git");
            let admin = PathBuf::from(
                fs::read_to_string(a.join(".git"))
                    .unwrap()
                    .trim()
                    .strip_prefix("gitdir: ")
                    .unwrap(),
            );
            hook(move |phase| {
                if phase == mode {
                    match mode {
                        0 => symlink(&src, &extra).unwrap(),
                        1 => fs::write(common.join("refs/heads/a"), "bad").unwrap(),
                        _ => {
                            fs::rename(&admin, admin.with_extension("old")).unwrap();
                            fs::write(&admin, "stop").unwrap()
                        }
                    }
                }
            });
            let err = crate::run_remove(
                &p,
                &env,
                &RemoveOptions {
                    target: Some("a".into()),
                    reparent: true,
                    ..Default::default()
                },
            )
            .unwrap_err()
            .to_string();
            if mode == 0 {
                assert!(err.contains("changed during removal preflight"), "{err}")
            }
            if mode < 2 {
                assert!(a.is_dir());
                for n in names {
                    assert_eq!(fs::read_link(k.join(n)).unwrap(), a.join(n))
                }
            } else {
                assert!(!a.exists(), "{err}");
                assert_eq!(fs::read(k.join("shared_cache/file")).unwrap(), b"new");
                assert!(fs::symlink_metadata(k.join("parent_only_cache")).is_err())
            }
        }
    }
}
