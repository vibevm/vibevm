//! Journaled in-place branch exchange. Recovery advances only from matching observed states.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
pub(crate) mod journal;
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
    repo.git_checked(
        &e.root,
        &["read-tree", "--dry-run", "-u", "-m", "HEAD", new],
    )?;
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
fn backups(repo: &RepoContext, j: &Exchange) -> WtResult<()> {
    for (side, e) in [("a", &j.a), ("b", &j.b)] {
        let name = format!("refs/vwt/backup/promote/{}/{side}", j.id);
        let out = repo.git(&e.root, &["rev-parse", "--verify", "--quiet", &name])?;
        if out.success && out.stdout_trimmed() == e.oid {
            continue;
        }
        repo.git_checked(&e.root, &["update-ref", "--no-deref", &name, &e.oid, ""])?;
    }
    Ok(())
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
    let run = || exchange_inner(repo, primary, linked, dry_run, wait, require);
    if dry_run {
        crate::git::audit::without_preview_writes(run)
    } else {
        run()
    }
}

fn exchange_inner(
    repo: &RepoContext,
    primary: &Path,
    linked: &Path,
    dry_run: bool,
    wait: Duration,
    require: impl Fn(&[(&Path, &Path)], Duration) -> WtResult<()>,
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
            if let Some((rec, true)) = crate::lease::inspect_worktree_lease_readonly(common, ep)? {
                return Err(WtError::WorktreeLeased {
                    worktree: ep.display().to_string(),
                    agent: rec.agent,
                    pid: rec.pid,
                    since: rec.acquired_at_epoch_secs.to_string(),
                    remedy: remedy.into(),
                });
            }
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
    let old: Option<Exchange> = journal::load(&p)?;
    let mut j = if let Some(j) = old.filter(|j| j.phase != "done") {
        if j.a.root != a || j.b.root != b {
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
        Exchange {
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
        j.phase = ["detach-b", "switch-a", "switch-b", "done"][usize::from(step)].into();
        journal::json(&p, &j)?;
        if step == 3 {
            return serde_json::to_value(j).map_err(|e| refused(&p, e.to_string()));
        }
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
