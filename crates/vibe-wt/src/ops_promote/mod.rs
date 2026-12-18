//! Journaled in-place branch exchange. Recovery advances only from matching observed states.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
pub(crate) mod journal;
use crate::ops_journal::*;
use crate::{
    error::{WtError, WtResult},
    git::{RepoContext, validate_branch_name},
    lock_guard::{refused, require},
    ops_remove::gates::{dirty_files_porcelain_z, resolve_worktree_git_dir},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
#[derive(Serialize, Deserialize, Debug)]
struct Endpoint {
    root: PathBuf,
    admin: PathBuf,
    branch: String,
    oid: String,
}
#[derive(Serialize, Deserialize, Debug)]
struct Exchange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    undo_of_op_id: Option<String>,
    id: String,
    a: Endpoint,
    b: Endpoint,
    phase: String,
}
fn branch(repo: &RepoContext, root: &Path) -> WtResult<Option<String>> {
    let out = repo.git(root, &["symbolic-ref", "-q", "--short", "HEAD"])?;
    match (out.success, out.status_code) {
        (true, _) => Ok(Some(out.stdout_trimmed())),
        (_, Some(1)) => Ok(None),
        _ => Err(refused(root, "cannot inspect symbolic HEAD")),
    }
}
fn endpoint(repo: &RepoContext, root: &Path) -> WtResult<Endpoint> {
    let branch = branch(repo, root)?
        .ok_or_else(|| refused(root, "detached worktree; select a checked-out branch"))?;
    validate_branch_name(&branch)?;
    Ok(Endpoint {
        root: root.into(),
        admin: resolve_worktree_git_dir(repo, root)?,
        oid: repo.git_checked(root, &["rev-parse", "--verify", "HEAD"])?,
        branch,
    })
}
fn ensure_base(repo: &RepoContext, e: &Endpoint) -> WtResult<()> {
    if resolve_worktree_git_dir(repo, &e.root)? != e.admin
        || repo.git_checked(
            &e.root,
            &["rev-parse", "--verify", &format!("refs/heads/{}", e.branch)],
        )? != e.oid
    {
        return Err(refused(
            &e.root,
            "registration or branch tip changed; inspect backup refs manually",
        ));
    }
    if !dirty_files_porcelain_z(repo, &e.root)?.is_empty() {
        return Err(refused(
            &e.root,
            "dirty worktree; commit or stash changes first",
        ));
    }
    Ok(())
}
fn checkout_ok(repo: &RepoContext, e: &Endpoint, new: &str) -> WtResult<()> {
    // A Git dry-run can accept ignored overwrites. Compare collapsed ignored paths
    // against incoming tracked paths (including both file/directory conflicts).
    fn paths(
        repo: &RepoContext,
        root: &Path,
        args: &[&str],
    ) -> WtResult<std::collections::BTreeSet<PathBuf>> {
        let out = repo.git(root, args)?;
        if !out.success {
            return Err(refused(root, "cannot enumerate collision candidates"));
        }
        out.stdout
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|b| {
                std::str::from_utf8(b)
                    .map(|p| PathBuf::from(p.trim_end_matches('/').to_lowercase()))
                    .map_err(|_| refused(root, "non-UTF-8 collision candidate; inspect manually"))
            })
            .collect()
    }
    let ignored = paths(
        repo,
        &e.root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )?;
    if !ignored.is_empty() {
        let incoming = paths(repo, &e.root, &["ls-tree", "-rz", "--name-only", new])?;
        for p in &ignored {
            if p.ancestors().any(|a| incoming.contains(a))
                || incoming
                    .range(p.clone()..)
                    .next()
                    .is_some_and(|q| q.starts_with(p))
            {
                return Err(refused(
                    &e.root,
                    format!(
                        "ignored path {} collides with incoming tracked path; move it manually",
                        p.display()
                    ),
                ));
            }
        }
    }
    // read-tree locks its input index even with --dry-run and --index-output.
    let tmp = tempfile::tempdir().map_err(|err| WtError::io(&e.root, err))?;
    let index = tmp.path().join("index");
    std::fs::copy(e.admin.join("index"), &index).map_err(|err| WtError::io(&index, err))?;
    let out = crate::run_git(
        &e.root,
        &["read-tree", "--dry-run", "-u", "-m", "HEAD", new],
        &[("GIT_INDEX_FILE", index.as_os_str())],
        None,
    )?;
    if !out.success {
        return Err(refused(
            &e.root,
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    Ok(())
}
fn state(repo: &RepoContext, j: &Exchange) -> WtResult<u8> {
    let a = branch(repo, &j.a.root)?;
    let b = branch(repo, &j.b.root)?;
    let x = &j.a.branch;
    let y = &j.b.branch;
    if matches!((&a,&b),(Some(l),Some(r)) if l==x&&r==y) {
        return Ok(0);
    }
    if b.is_none() && repo.git_checked(&j.b.root, &["rev-parse", "HEAD"])? == j.b.oid {
        if a.as_ref() == Some(x) {
            return Ok(1);
        }
        if a.as_ref() == Some(y) {
            return Ok(2);
        }
    }
    if a.as_ref() == Some(y) && b.as_ref() == Some(x) {
        return Ok(3);
    }
    Err(refused(
        &j.a.root,
        "unexpected HEADs; inspect journal and backup refs before recovery",
    ))
}
fn backups(repo: &RepoContext, j: &Exchange) -> WtResult<[String; 2]> {
    let mut unified = [String::new(), String::new()];
    for (dest, (side, e)) in unified.iter_mut().zip([("a", &j.a), ("b", &j.b)]) {
        let names = backup_refs::exchange_names(&e.branch, &j.id, side);
        *dest = names[0].clone();
        for name in names {
            let out = repo.git(
                &e.root,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{name}^{{commit}}"),
                ],
            )?;
            if out.success {
                if out.stdout_trimmed() != e.oid {
                    return Err(refused(&e.root, format!("unexpected backup {name}")));
                }
                continue;
            }
            repo.git_checked(&e.root, &["update-ref", "--no-deref", &name, &e.oid, ""])?;
        }
    }
    Ok(unified)
}
/// Exchange branches rooted at `primary` and `linked`, or recover their unfinished exchange.
/// Pass the same paths to resume. The returned document is suitable for `--json`.
/// ```
/// let _operation = vibe_wt::ops_promote::promote;
/// ```
pub fn promote(
    repo: &RepoContext,
    primary: &Path,
    linked: &Path,
    dry_run: bool,
    wait: Duration,
) -> WtResult<serde_json::Value> {
    exchange(repo, primary, linked, dry_run, wait, |ends, wait| {
        require(ends, wait, repo.lock_scope)
    })
}
fn exchange(
    repo: &RepoContext,
    primary: &Path,
    linked: &Path,
    dry_run: bool,
    wait: Duration,
    require: impl Fn(&[(&Path, &Path)], Duration) -> WtResult<()>,
) -> WtResult<serde_json::Value> {
    let run = || {
        exchange_inner(
            repo,
            primary,
            linked,
            dry_run,
            wait,
            require,
            || {},
            None,
            |_| Ok(()),
        )
    };
    if dry_run {
        crate::git::audit::without_preview_writes(run)
    } else {
        run()
    }
}

pub(crate) fn promote_for_undo_with_hook(
    repo: &RepoContext,
    e: &JournalEntry,
    dry: bool,
    wait: Duration,
    hook: impl FnMut(&str) -> WtResult<()>,
) -> WtResult<()> {
    let (Some(a), Some(b)) = (&e.worktree_path, &e.swap_other_path) else {
        return Err(refused(&repo.git_common_dir, "missing swap paths"));
    };
    exchange_inner(
        repo,
        a,
        b,
        dry,
        wait,
        |ends, w| require(ends, w, repo.lock_scope),
        || {},
        Some(e),
        hook,
    )
    .map(|_| ())
}
fn exchange_inner(
    repo: &RepoContext,
    primary: &Path,
    linked: &Path,
    dry_run: bool,
    wait: Duration,
    require: impl Fn(&[(&Path, &Path)], Duration) -> WtResult<()>,
    before_done: impl Fn(),
    undo: Option<&JournalEntry>,
    mut hook: impl FnMut(&str) -> WtResult<()>,
) -> WtResult<serde_json::Value> {
    let roots = repo.list_worktrees()?;
    let a = crate::git::canonicalize_with_parents(primary);
    let b = crate::git::canonicalize_with_parents(linked);
    if a == b || ![&a, &b].iter().all(|p| roots.iter().any(|r| &r.path == *p)) {
        return Err(refused(
            primary,
            "select two distinct registered worktrees in this repository",
        ));
    }
    let remedy = "wait for the active agent to exit, or keep working in a sibling via `vibe agent <agent> +child`";
    let common = &repo.git_common_dir;
    let mut _endpoint_leases: Vec<crate::lease::MutationLeaseGuard> = Vec::new();
    let mut endpoints = vec![&a, &b];
    endpoints.sort_unstable();
    endpoints.dedup();
    for ep in endpoints {
        if dry_run {
            crate::lease::ensure_unleased_strict_readonly(common, ep, remedy)?;
        } else {
            _endpoint_leases.push(crate::lease::acquire_mutation_lease_guard(
                common, ep, remedy,
            )?);
        }
    }
    let dir = repo.git_common_dir.join("vwt/journal");
    let p = dir.join("promote.json");
    let _lease = if dry_run {
        None
    } else {
        let l = journal::lease(&repo.git_common_dir)?;
        journal::dir(&dir)?;
        Some(l)
    };
    let jlock = if dry_run {
        None
    } else {
        Some(acquire_journal_lock(common)?)
    };
    let old: Option<Exchange> = journal::load(&p)?;
    if let Some(e) = undo
        && (!list_entries(common)?.contains(e)
            || e.verb != JournalVerb::Swap
            || writers::read_pending_merge_undo_readonly(common)?.is_some())
    {
        return Err(refused(&p, "swap row changed or merge pending"));
    }
    let undo_of_op_id = undo.map(|e| e.op_id.clone());
    let mut j = if let Some(j) = old.filter(|j| j.phase != "done") {
        if j.undo_of_op_id != undo_of_op_id || j.a.root != a || j.b.root != b {
            return Err(refused(
                &p,
                "an unfinished promotion owns the journal; resume its recorded paths",
            ));
        }
        j
    } else {
        let a = endpoint(repo, &a)?;
        let b = endpoint(repo, &b)?;
        if a.branch == b.branch {
            return Err(refused(primary, "duplicate branch"));
        }
        if let Some(e) = undo
            && (e.undone_at_ms.is_some()
                || e.swap_other_branch.as_ref() != Some(&a.branch)
                || e.swap_other_oid.as_ref() != Some(&a.oid)
                || e.branch.as_ref() != Some(&b.branch)
                || e.before_oid.as_ref() != Some(&b.oid))
        {
            return Err(refused(&p, "swap endpoints changed or already undone"));
        }
        Exchange {
            undo_of_op_id,
            id: format!(
                "{}-{}",
                chrono::Utc::now().format("%Y%m%dT%H%M%S%.9fZ"),
                std::process::id()
            ),
            a,
            b,
            phase: "planned".into(),
        }
    };
    let env = crate::WtEnv::from_process();
    for _ in 0..4 {
        require(&[(&j.a.root, &j.a.admin), (&j.b.root, &j.b.admin)], wait)?;
        ensure_base(repo, &j.a)?;
        ensure_base(repo, &j.b)?;
        let step = state(repo, &j)?;
        if step <= 1 {
            checkout_ok(repo, &j.a, &j.b.oid)?;
        }
        if step <= 2 {
            checkout_ok(repo, &j.b, &j.a.oid)?;
        }
        if dry_run {
            return serde_json::to_value(&j).map_err(|e| refused(&p, e.to_string()));
        }
        if step == 3 {
            let swap = || {
                crate::local_history::hooks::swap_worktree_paths(common, &env, &j.a.root, &j.b.root)
            };
            if let Some(e) = undo {
                mark_entry_undone_locked(
                    common,
                    jlock
                        .as_ref()
                        .ok_or_else(|| refused(&p, "missing journal lock"))?,
                    &e.op_id,
                    chrono::Utc::now().timestamp_millis() as u64,
                )?;
                hook("before-done")?;
                j.phase = "done".into();
                journal::json(&p, &j)?;
                swap();
                return Ok(serde_json::Value::Null);
            }
            let [a, b] = backups(repo, &j)?;
            let mut entry = JournalEntry::new(
                JournalVerb::Swap,
                true,
                format!("swapped `{}` and `{}`", j.a.branch, j.b.branch),
            );
            entry.idempotency_key = Some(format!("promote:{}", j.id));
            entry.worktree_path = Some(j.a.root.clone());
            entry.branch = Some(j.a.branch.clone());
            entry.before_oid = Some(j.a.oid.clone());
            entry.after_oid = Some(j.b.oid.clone());
            entry.swap_other_path = Some(j.b.root.clone());
            entry.swap_other_branch = Some(j.b.branch.clone());
            entry.swap_other_oid = Some(j.b.oid.clone());
            entry.backup_refs = vec![a, b];
            let id = append_entry_locked(
                common,
                jlock
                    .as_ref()
                    .ok_or_else(|| refused(&p, "missing journal lock"))?,
                &entry,
            )?;
            before_done();
            j.phase = "done".into();
            journal::json(&p, &j)?;
            swap();
            let mut val = serde_json::to_value(j).map_err(|e| refused(&p, e.to_string()))?;
            val["undo_id"] = serde_json::json!(id);
            return Ok(val);
        }
        j.phase = ["detach-b", "switch-a", "switch-b"][usize::from(step)].into();
        journal::json(&p, &j)?;
        hook(&j.phase)?;
        backups(repo, &j)?;
        let (root, args) = match step {
            0 => (
                &j.b.root,
                vec![
                    "switch",
                    "--detach",
                    "--no-overwrite-ignore",
                    "--",
                    &j.b.oid,
                ],
            ),
            1 => (
                &j.a.root,
                vec!["switch", "--no-overwrite-ignore", "--", &j.b.branch],
            ),
            _ => (
                &j.b.root,
                vec!["switch", "--no-overwrite-ignore", "--", &j.a.branch],
            ),
        };
        crate::local_history::hooks::before_worktree_mutation(
            common,
            root,
            &env,
            Some(&j.id),
            crate::local_history::HistoryReason::SwitchInPlace,
            Some("promote"),
        );
        repo.git_checked(root, &args).map_err(|e| {
            let e = crate::lock_guard::mutation_error(root, e);
            refused(
                root,
                format!("{e}; keep both paths and resume using {}", p.display()),
            )
        })?;
    }
    Err(WtError::SafetyGate {
        gate: "promotion".into(),
        path: p,
        reason: "exchange did not converge".into(),
    })
}

#[cfg(test)]
#[test]
fn lease_guard_and_zero_write_preview_with_injected_probe() {
    exchange_case(false)
}
#[cfg(test)]
#[test]
fn promote_holds_journal_lock_against_history_zero_gc_through_done() {
    exchange_case(true)
}
#[cfg(test)]
fn exchange_case(gc: bool) {
    use std::{fs, process::Command};
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("main");
    let linked = t.path().join("linked");
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&["init", "-b", "main"]);
    git(&["config", "user.name", "test"]);
    git(&["config", "user.email", "t@example.org"]);
    git(&["commit", "--allow-empty", "-m", "base"]);
    git(&["worktree", "add", "-b", "topic", linked.to_str().unwrap()]);
    let repo = crate::git::audit::without_preview_writes(|| RepoContext::discover(&root)).unwrap();
    let common = &repo.git_common_dir;
    let vwt = common.join("vwt");
    if gc {
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let repo2 = RepoContext::discover(&root).unwrap();
                barrier.wait();
                let blocked = try_acquire_journal_lock_nonblocking(common)
                    .unwrap()
                    .is_none();
                barrier.wait();
                assert!(blocked);
                let report = gc_expired_history(&repo2, 0, false).unwrap();
                let j: Exchange = journal::load(&vwt.join("journal/promote.json"))
                    .unwrap()
                    .unwrap();
                assert_eq!(j.phase, "done");
                assert_eq!(report.expired_journal_entries, 1);
                assert_eq!(report.expired_backup_refs.len(), 4);
            });
            exchange_inner(
                &repo,
                &root,
                &linked,
                false,
                Duration::ZERO,
                |_, _| Ok(()),
                || {
                    barrier.wait();
                    barrier.wait();
                },
                None,
                |_| Ok(()),
            )
            .unwrap();
            worker.join().unwrap();
        });
        return;
    }
    let run = |dry| exchange(&repo, &root, &linked, dry, Duration::ZERO, |_, _| Ok(()));
    assert!(!vwt.exists());
    run(true).unwrap();
    assert!(!vwt.exists());
    for ep in [&linked, &root] {
        let _lease = crate::lease::acquire_agent_lease(common, ep, None, "agent").unwrap();
        for dry in [true, false] {
            assert!(matches!(run(dry), Err(WtError::WorktreeLeased { .. })));
            assert_eq!(branch(&repo, &root).unwrap().as_deref(), Some("main"));
            assert_eq!(branch(&repo, &linked).unwrap().as_deref(), Some("topic"));
        }
    }
    let lease = crate::lease::acquire_agent_lease(common, &linked, None, "agent").unwrap();
    let record = fs::read_dir(vwt.join("leases"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .unwrap();
    let bytes = fs::read(&record).unwrap();
    drop(lease);
    fs::write(&record, bytes).unwrap();
    run(false).unwrap();
    assert!(!record.exists());
    assert_eq!(branch(&repo, &root).unwrap().as_deref(), Some("topic"));
    assert_eq!(branch(&repo, &linked).unwrap().as_deref(), Some("main"));
}

#[cfg(test)]
mod tests;
