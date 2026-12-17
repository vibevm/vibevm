//! Local fast-forward by default; remote writes use the observed destination OID.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::cli::PushArgs;
fn local_safe(p: &Path, dest: &str) -> WtResult<()> {
    let mut o = run_git(p, &["worktree", "list", "--porcelain", "-z"], &[], None)?;
    if !o.success && o.status_code == Some(129) {
        o = run_git(p, &["worktree", "list", "--porcelain"], &[], None)?;
    }
    if !o.success {
        return Err(error("cannot verify target checkout state"));
    }
    let needle = format!("branch {dest}");
    let sep = if o.stdout.contains(&0) { b'\0' } else { b'\n' };
    if o.stdout
        .split(|&b| b == sep)
        .any(|s| s.strip_suffix(b"\r").unwrap_or(s) == needle.as_bytes())
    {
        return Err(error(
            "destination is checked out; fast-forward from its worktree instead",
        ));
    }
    if run_git(p, &["symbolic-ref", "-q", dest], &[], None)?.success {
        return Err(error("symbolic destination is not a local branch tip"));
    }
    Ok(())
}
pub(super) fn run(p: &Path, a: &PushArgs, publish: bool) -> WtResult<Value> {
    let s = Source::get(p)?;
    idle(p)?;
    if !a.allow_dirty {
        clean(p)?
    }
    if publish || a.remote.is_some() {
        return remote(p, a, &s);
    }
    if a.to.is_some() || a.force_with_lease || a.allow_dirty || a.expected_oid.is_some() {
        return Err(error(
            "--to, --allow-dirty, --force-with-lease and --expected-oid require remote publication",
        ));
    }
    let name = target(p, a.target.as_deref())?;
    validate_branch_name(&name)?;
    let dest = format!("refs/heads/{name}");
    let old = oid(p, &dest)?;
    let mut r = json!({"operation":"push","mode":"local","destination":dest,"old":old,"new":s.head,"dry_run":a.dry_run,"backup":null});
    if old == s.head {
        return Ok(r);
    }
    local_safe(p, &dest)?;
    if !ancestor(p, &old, &s.head)? {
        return Err(error(
            "destination is not an ancestor; local push is fast-forward only",
        ));
    }
    if a.dry_run {
        return Ok(r);
    }
    let save = backup::create(p, &name, &old)?;
    s.check(p)?;
    local_safe(p, &dest)?;
    git(p, &["update-ref", "--no-deref", &dest, &s.head, &old])?;
    r["backup"] = json!(save);
    Ok(r)
}
fn remote(p: &Path, a: &PushArgs, s: &Source) -> WtResult<Value> {
    let remote = a.remote.as_deref().unwrap_or("origin");
    if remote.starts_with('-') || !git(p, &["remote"])?.lines().any(|r| r == remote) {
        return Err(error("select a configured remote with --remote <name>"));
    }
    if a.to.is_some() && a.target.is_some() {
        return Err(error("specify the remote destination only once"));
    }
    let name = a.to.as_ref().or(a.target.as_ref()).unwrap_or(&s.branch);
    validate_branch_name(name)?;
    let dest = format!("refs/heads/{name}");
    git(p, &["check-ref-format", &dest])?;
    if a.expected_oid.is_some() && !a.force_with_lease {
        return Err(error("--expected-oid requires --force-with-lease"));
    }
    let mut report = json!({"operation":"publish","mode":"remote","remote":remote,"destination":dest,"new":s.head,"dry_run":a.dry_run,"old":null,"backup":null});
    if a.dry_run {
        report["remote_state"] = json!("not_observed");
        return Ok(report);
    }
    let urls = git(p, &["remote", "get-url", "--push", "--all", remote])?;
    if urls.lines().count() != 1 {
        return Err(error("remote must have exactly one push endpoint"));
    }
    if git(
        p,
        &[
            "config",
            "--bool",
            "--get",
            &format!("remote.{remote}.mirror"),
        ],
    )
    .is_ok_and(|s| s == "true")
    {
        return Err(error("refusing a mirror remote"));
    }
    let repo = crate::RepoContext::discover(p)?;
    let tracking = format!("refs/remotes/{remote}/{name}");
    git(p, &["check-ref-format", &tracking])?;
    let expected = if a.force_with_lease {
        if let Some(expected) = a.expected_oid.as_deref() {
            if !expected.is_empty()
                && (expected.len() != s.head.len()
                    || !expected.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(error("invalid --expected-oid"));
            }
            expected.to_owned()
        } else {
            oid(p, &tracking).ok().or_else(|| {
                crate::family::FamilyStore::new(&repo.git_common_dir)
                    .read().ok()?.branches.values().find_map(|branch| {
                        let cache = branch.remote_cache.as_ref()?;
                        (cache.tracking_ref.as_deref() == Some(tracking.as_str()))
                            .then(|| cache.remote_oid.clone()).flatten()
                            .filter(|oid| !oid.is_empty())
                    })
            }).ok_or_else(|| error(format!(
                "no locally observed remote state for {remote}/{name}; fetch or inspect first, or pass --expected-oid"
            )))?
        }
    } else {
        let observation = git(p, &["ls-remote", "--refs", "--", &urls, &dest])?;
        if observation.is_empty() {
            String::new()
        } else {
            let (oid, r) = observation
                .split_once('\t')
                .ok_or_else(|| error("invalid remote observation"))?;
            if r != dest || oid.len() != s.head.len() || !oid.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(error("ambiguous remote observation"));
            }
            oid.to_owned()
        }
    };
    let old = (!expected.is_empty()).then_some(expected.as_str());
    if !a.force_with_lease && old == Some(&s.head) {
        report["old"] = json!(old);
        return Ok(report);
    }
    if let Some(old) = old.filter(|_| !a.force_with_lease) {
        if oid(p, old).is_err() {
            git(
                p,
                &[
                    "fetch",
                    "--no-tags",
                    "--no-write-fetch-head",
                    "--no-recurse-submodules",
                    "--refmap=",
                    "--",
                    &urls,
                    &dest,
                ],
            )?;
            oid(p, old)?;
        }
        if !a.force_with_lease && !ancestor(p, old, &s.head)? {
            return Err(error(
                "remote branch diverged; inspect it before requesting --force-with-lease",
            ));
        }
    }
    s.check(p)?;
    let _backup_gc_guard =
        crate::ops_journal::writers::InFlightBackupScope::enter(&repo.git_common_dir)?;
    let save = backup::create(
        p,
        name,
        old.filter(|old| oid(p, old).is_ok()).unwrap_or(&s.head),
    )?;
    let lease = format!("--force-with-lease={dest}:{}", old.unwrap_or_default());
    let refspec = format!("{}:{dest}", s.head);
    git(
        p,
        &[
            "-c",
            "push.followTags=false",
            "push",
            "--no-follow-tags",
            "--recurse-submodules=no",
            &lease,
            "--",
            remote,
            &refspec,
        ],
    )
    .map_err(|e| {
        error(format!(
            "{e}; inspect the remote destination before retrying; local backup {save}"
        ))
    })?;
    git(p, &["update-ref", &tracking, &s.head])?;
    crate::ops_journal::writers::record_publish_journal(
        &repo.git_common_dir,
        p,
        &s.branch,
        old,
        &s.head,
        format!("{remote}:{dest}"),
        save.clone(),
    )?;
    report["old"] = json!(old);
    report["backup"] = json!(save);
    Ok(report)
}
