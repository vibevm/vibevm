#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{checkouts::*, *};
use crate::ops_trash::{self as trash, UndoTrashLockProbe::*, ValidatedUndoTrashToken as Token};
#[derive(Serialize, Deserialize, Default, Clone)]
struct UndoMergeMarker {
    op_id: String,
    phase: String,
    trash_id: Option<String>,
    trash_payload_identity: Option<(u64, u64)>,
    pre_restore_old_git_sha256: Option<String>,
    pre_restore_source_branch_oid: Option<String>,
    target_checkout: Option<Checkout>,
    kept_source_checkout: Option<Checkout>,
    #[serde(default)]
    extras_done: bool,
}
fn ready(c: &Path, n: &RemovedNodeRecord) -> WtResult<bool> {
    Ok(matches!(
        trash::classify_undo_trash_id_readonly(
            c,
            n.trash_id.as_deref(),
            n.purged_immediately,
            &n.worktree_path,
            n.branch.as_deref(),
            n.head_oid.as_deref(),
            n.reclaimed_slot
        )?,
        trash::TrashNodeDisposition::ReadyExists
    ))
}
fn token(
    repo: &RepoContext,
    a: &SlotAllocator,
    n: &RemovedNodeRecord,
    to: Option<&str>,
    live: bool,
) -> WtResult<Token> {
    trash::preflight_undo_trash_token_readonly(
        repo,
        a,
        need(n.trash_id.as_deref())?,
        &n.worktree_path,
        n.branch.as_deref(),
        n.head_oid.as_deref(),
        n.reclaimed_slot,
        to,
        live,
    )
}
fn unattached(repo: &RepoContext, b: &str, from: &str, to: &str) -> WtResult<Option<String>> {
    let cur = tip(repo, b)?;
    if open(repo, b)?.is_some() || cur.as_deref().is_some_and(|v| v != from && v != to) {
        return Err(err(format!("branch {b} occupied or diverged")));
    }
    Ok(cur)
}
fn finish(repo: &RepoContext, cfg: &ResolvedConfig, n: &RemovedNodeRecord) -> WtResult<()> {
    family::restore_removed_family_node(repo, n)?;
    let trees: Vec<_> = repo.list_worktrees()?.into_iter().map(|w| w.path).collect();
    if let Some(donor) = trees.iter().find(|p| **p != n.worktree_path) {
        hydrate::hydrate_protected_with_force(
            repo,
            donor,
            &n.worktree_path,
            cfg,
            &trees,
            &vibe_reflink::CapabilityCache::new(),
            crate::display::DisplayPolicy::Quiet,
            &Default::default(),
            false,
        )?;
    }
    Ok(())
}
pub(super) fn restore(
    repo: &RepoContext,
    env: &WtEnv,
    e: &JournalEntry,
    paths: &Paths,
    lock: Option<&JournalLockGuard>,
    fps: UndoMergeFailpoints,
    r: &mut UndoReport,
    consent: (bool, bool),
    ups: &mut Vec<(HookContext, hooks::resources::ApprovedResourcePlan)>,
) -> WtResult<()> {
    let c = &repo.git_common_dir;
    let cfg = ResolvedConfig::load(
        repo,
        repo.worktree_root.as_deref(),
        env,
        &Default::default(),
    )?;
    let a = SlotAllocator::new(c, &repo.repo_name, cfg.port_stride);
    let prepare = |n: &RemovedNodeRecord,
                   path: &Path,
                   r: &mut UndoReport,
                   ups: &mut Vec<_>|
     -> WtResult<()> {
        let cfg = ResolvedConfig::load(repo, Some(path), env, &Default::default())?;
        if cfg.resources.is_empty() {
            return Ok(());
        }
        let ctx = ops_switch::resources::context(
            repo,
            &cfg,
            &n.worktree_path,
            n.branch.as_deref().unwrap_or("detached"),
            &repo.default_branch_with_offline(true)?.branch,
            n.reclaimed_slot,
        );
        r.planned_resources
            .extend(hooks::resources::preview_resources(
                &cfg.resources,
                &ctx,
                Some(&c.to_string_lossy()),
                false,
            )?);
        if !r.dry_run {
            let p = hooks::resources::collect_approved_resources(
                repo,
                &cfg.resources,
                &ops_switch::init::load_approvals(env)?,
                consent.0,
                consent.1,
                true,
                false,
            )?;
            ups.push((ctx, p))
        }
        Ok(())
    };
    let mut doc = family::FamilyStore::new(c).read()?;
    if e.verb == Remove {
        let mut seen = Paths::new();
        let mut branches = BTreeSet::new();
        let mut slots = BTreeSet::new();
        let mut plans = vec![];
        if e.removed_nodes.is_empty() {
            return Err(err("empty removal"));
        }
        for n in e.removed_nodes.iter().rev() {
            if !seen.insert(canonicalize_with_parents(&n.worktree_path)) {
                return Err(err("duplicate path"));
            }
            let oid = need(n.head_oid.as_deref())?;
            commit(repo, oid)?;
            if let Some(b) = &n.branch {
                if !branches.insert(b) {
                    return Err(err("duplicate branch"));
                }
                unattached(repo, b, oid, oid)?;
                r.restored_branches.push(b.clone());
            }
            let plan = if ready(c, n)? {
                if n.reclaimed_slot.is_some_and(|s| s == 0 || !slots.insert(s)) {
                    return Err(err("duplicate or primary slot"));
                }
                family::plan_removed_family_node(&mut doc, n, None)?;
                let tok = token(repo, &a, n, None, !r.dry_run)?;
                prepare(n, &tok.payload_path, r, ups)?;
                Some(tok)
            } else {
                need(n.branch.as_ref())?;
                r.expired_trash_paths.push(n.worktree_path.clone());
                None
            };
            plans.push((n, oid, plan));
        }
        if !r.dry_run {
            for (n, oid, t) in plans {
                if let Some(t) = t {
                    trash::trash_restore_with_held_leases(repo, &a, &t, fps.trash)
                        .map_err(|x| x.0)?;
                    finish(repo, &cfg, n)?
                } else {
                    let b = need(n.branch.as_deref())?;
                    if unattached(repo, b, oid, oid)?.is_none() {
                        cas(repo, b, "", oid)?
                    }
                }
            }
        }
        return Ok(());
    }
    let src = Side::new(e, false)?;
    let dst = Side::new(e, true)?;
    let rec = e.removed_nodes.first();
    let moving = dst.from != dst.to;
    let marker = c.join("vwt/journal/undo-merge.json");
    let old: Option<UndoMergeMarker> = journal::load(&marker)?;
    let mut m = old.filter(|m| m.phase != "done").unwrap_or_default();
    if rec.is_none() && (m.trash_id.is_some() || m.trash_payload_identity.is_some()) {
        return Err(err("unexpected trash marker without removed node"));
    }
    let resume = !m.phase.is_empty();
    if resume
        && (m.op_id != e.op_id
            || m.phase != "active"
            || m.trash_id.is_some() != m.trash_payload_identity.is_some())
    {
        return Err(err("invalid merge marker"));
    }
    commit(repo, src.to)?;
    let extra = e.merge_extra.clone().unwrap_or_default();
    if !m.extras_done {
        for b in &extra.extra_deleted_branches {
            commit(repo, &b.tip_oid)?;
            if tip(repo, &b.branch)?.is_some() || open(repo, &b.branch)?.is_some() {
                return Err(err(format!(
                    "deleted branch {} has been recreated",
                    b.branch
                )));
            }
        }
        if extra.deferred_source_only {
            unattached(repo, src.b, src.to, src.to)?;
        }
        if let Some(b) = &extra.switched_to_branch {
            let p = need(e.worktree_path.as_deref())?;
            if open(repo, b)?.as_deref() != Some(p)
                || !crate::ops_remove::gates::dirty_files_porcelain_z(repo, p)?.is_empty()
            {
                return Err(err("retained source checkout changed or is dirty"));
            }
        }
        if !extra.carried_files.is_empty() {
            crate::ops_merge::place_fate::restore_carry(
                repo,
                need(e.target_worktree_path.as_deref())?,
                &extra,
                true,
            )?;
        }
    }
    let rewind = (src.from != src.to).then_some(src.to);
    let mut fresh = None;
    if !resume {
        m.op_id = e.op_id.clone();
        m.phase = "active".into();
        if moving {
            m.target_checkout = dst.preflight(repo, paths, !r.dry_run)?;
        }
    }
    if let Some(n) = rec {
        if e.removed_nodes.len() != 1
            || n.branch.as_deref() != Some(src.b)
            || n.head_oid.as_deref() != Some(src.from)
            || Some(&n.worktree_path) != e.worktree_path.as_ref()
        {
            return Err(err("merge source mismatch"));
        }
        if let Some(tid) = &m.trash_id
            && n.trash_id.as_ref() != Some(tid)
        {
            return Err(err("trash id changed"));
        }
        if !resume && ready(c, n)? {
            family::plan_removed_family_node(&mut doc, n, None)?;
            let t = token(repo, &a, n, rewind, !r.dry_run)?;
            m.trash_id = Some(t.trash_id().into());
            m.trash_payload_identity = Some(t.payload_identity());
            m.pre_restore_old_git_sha256 = t.old_git_sha256().map(str::to_owned);
            m.pre_restore_source_branch_oid = tip(repo, src.b)?;
            fresh = Some(t);
        }
        if m.trash_id.is_none() {
            if resume && ready(c, n)? {
                return Err(err("trash reappeared"));
            }
            unattached(repo, src.b, src.from, src.to)?;
            r.expired_trash_paths.push(n.worktree_path.clone());
        }
        r.restored_branches.push(src.b.into());
    } else if rewind.is_some()
        && !resume
        && extra.switched_to_branch.is_none()
        && !extra.deferred_source_only
    {
        m.kept_source_checkout = src.preflight(repo, paths, !r.dry_run)?;
    }
    let probe = |n: &RemovedNodeRecord, tid: &str, id, proof, save| {
        trash::inspect_or_reconcile_undo_trash_under_lock(
            repo,
            &a,
            tid,
            id,
            m.pre_restore_old_git_sha256.as_deref(),
            m.pre_restore_source_branch_oid.as_deref(),
            &n.worktree_path,
            Some(src.b),
            Some(src.from),
            src.to,
            n.reclaimed_slot,
            proof,
            save,
        )
    };
    if let (Some(n), Some(tid), Some(id)) = (rec, &m.trash_id, m.trash_payload_identity) {
        let payload = if let Some(t) = fresh.as_ref() {
            t.payload_path.clone()
        } else if r.dry_run {
            trash::ledger::inspect_pending_merge_payload_readonly(
                repo,
                &a,
                tid,
                id,
                m.pre_restore_old_git_sha256.as_deref(),
                m.pre_restore_source_branch_oid.as_deref(),
                &n.worktree_path,
                Some(src.b),
                src.from,
                src.to,
                n.reclaimed_slot,
            )?
        } else {
            match probe(n, tid, id, None, false)? {
                CommittedSource => n.worktree_path.clone(),
                ProvenRolledBackReady => token(repo, &a, n, rewind, true)?.payload_path,
                HaltedOrForeign(why) => return Err(err(why)),
            }
        };
        prepare(n, &payload, r, ups)?;
    }
    let Some(l) = lock else { return Ok(()) };
    if !resume {
        journal::dir(&c.join("vwt/journal"))?;
        journal::json(&marker, &m)?;
    }
    let done = |mut state: UndoMergeMarker| {
        state.phase = "done".into();
        journal::json(&marker, &state)
    };
    if moving {
        let mut rolled = false;
        if let Err(e) = dst.apply(
            repo,
            paths,
            m.target_checkout.as_ref(),
            resume,
            false,
            &mut rolled,
        ) {
            if rolled {
                done(m)?
            }
            return Err(e);
        }
    }
    let compensate = |original: WtError| -> WtResult<()> {
        if moving {
            if fps.fail_compensate_target {
                return Err(err("target compensation interrupted"));
            }
            let reverse = Side {
                from: dst.to,
                to: dst.from,
                ..dst
            };
            reverse.apply(
                repo,
                paths,
                m.target_checkout.as_ref(),
                false,
                false,
                &mut false,
            )?;
        }
        done(m.clone())?;
        Err(original)
    };
    if let Some(n) = rec {
        if let (Some(tid), Some(id)) = (&m.trash_id, m.trash_payload_identity) {
            let probe = |proof, save| probe(n, tid, id, proof, save);
            let committed = if resume {
                match probe(None, true)? {
                    CommittedSource => true,
                    ProvenRolledBackReady => false,
                    HaltedOrForeign(why) => return Err(err(why)),
                }
            } else {
                false
            };
            if !committed {
                let t = match fresh {
                    Some(t) => t,
                    None => {
                        family::plan_removed_family_node(&mut doc, n, None)?;
                        token(repo, &a, n, rewind, true)?
                    }
                };
                if t.payload_identity() != id
                    || t.old_git_sha256() != m.pre_restore_old_git_sha256.as_deref()
                {
                    return Err(err("staged trash changed"));
                }
                if let Err((e, completed)) =
                    trash::trash_restore_with_held_leases(repo, &a, &t, fps.trash)
                {
                    if matches!(probe(Some(completed), false), Ok(ProvenRolledBackReady)) {
                        return compensate(e);
                    }
                    return Err(e);
                }
            }
            finish(repo, &cfg, n)?;
        } else {
            let cur = unattached(repo, src.b, src.from, src.to)?;
            if cur.as_deref() != Some(src.to)
                && let Err(e) = cas(repo, src.b, cur.as_deref().unwrap_or(""), src.to)
            {
                return compensate(e);
            }
        }
    } else if rewind.is_some() && extra.switched_to_branch.is_none() && !extra.deferred_source_only
    {
        let mut rolled = false;
        if let Err(e) = src.apply(
            repo,
            paths,
            m.kept_source_checkout.as_ref(),
            resume,
            fps.stop_between_kept_cas_and_sync,
            &mut rolled,
        ) {
            if rolled {
                return compensate(e);
            }
            return Err(e);
        }
    }
    if !m.extras_done {
        for b in &extra.extra_deleted_branches {
            let oid = if b.branch == src.b {
                src.to
            } else {
                &b.tip_oid
            };
            cas(repo, &b.branch, "", oid)?;
            r.restored_branches.push(b.branch.clone());
        }
        if extra.deferred_source_only && tip(repo, src.b)?.is_none() {
            cas(repo, src.b, "", src.to)?;
            r.restored_branches.push(src.b.into());
        }
        if let Some(previous) = &extra.switched_to_branch {
            let p = need(e.worktree_path.as_deref())?;
            if !paths.contains(&canonicalize_with_parents(p)) {
                return Err(err("source not leased"));
            }
            repo.git_checked(p, &["switch", "--", src.b])?;
            crate::family::record_in_place_switch(
                &family::FamilyStore::new(c),
                p,
                src.b,
                src.to,
                Some(previous),
                None,
                None,
                None,
                None,
            )?;
        }
        if !extra.carried_files.is_empty() {
            crate::ops_merge::place_fate::restore_carry(
                repo,
                need(e.target_worktree_path.as_deref())?,
                &extra,
                false,
            )?;
        }
        if moving
            || rewind.is_some()
            || extra.deferred_source_only
            || !extra.extra_deleted_branches.is_empty()
        {
            family::reconcile(&family::FamilyStore::new(c))?;
        }
        m.extras_done = true;
        journal::json(&marker, &m)?;
    }
    stamp(c, l, e)?;
    if fps.stop_stamped_before_done {
        return Err(err("interrupted before done"));
    }
    done(m)
}
