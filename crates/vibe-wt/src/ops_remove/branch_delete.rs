#![deny(unsafe_code)]
//! Ordinary deletion consumes the source tip from the integration proof, not a fresh tip.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::*;
use crate::git::integration::IntegrationCheck;
pub(super) fn maybe_delete_branch(
    repo: &RepoContext,
    proof: &IntegrationCheck,
    force: bool,
    backup: &mut Option<String>,
) -> WtResult<bool> {
    if !force && !proof.commits_reachable() {
        return Ok(false);
    }
    let branch = &proof.branch;
    let tip = proof
        .source_oid
        .as_deref()
        .ok_or_else(|| WtError::SafetyGate {
            gate: "branch-delete".into(),
            path: repo.git_common_dir.clone(),
            reason: "missing proven tip".into(),
        })?;
    if force && !proof.commits_reachable() && backup.is_none() {
        let name = unmerged::format_unified_backup_ref(branch);
        let c = &repo.git_common_dir;
        repo.git_checked(
            c,
            &[
                "--git-dir",
                &c.to_string_lossy(),
                "update-ref",
                "--no-deref",
                &name,
                tip,
                "",
            ],
        )?;
        *backup = Some(name);
    }
    delete_proven(repo, branch, tip)
}
pub(crate) fn delete_proven(repo: &RepoContext, branch: &str, tip: &str) -> WtResult<bool> {
    let common = &repo.git_common_dir;
    let retained = |reason: &str| WtError::SafetyGate {
        gate: "branch-delete".into(),
        path: common.clone(),
        reason: format!("branch `{branch}` retained: {reason}"),
    };
    let listing = repo.git(common, &["worktree", "list", "--porcelain", "-z"])?;
    if !listing.success || !listing.stdout.ends_with(b"\0\0") {
        return Err(retained("could not verify checkout occupancy"));
    }
    let reference = format!("refs/heads/{branch}");
    let occupied = format!("branch {reference}");
    if listing
        .stdout
        .split(|b| *b == 0)
        .any(|field| field == occupied.as_bytes())
    {
        return Err(retained("checked out in another worktree"));
    }
    if unmerged::read_bare_head_branch_ref(repo)?.as_deref() == Some(&reference) {
        return Err(retained("bare repository HEAD points to it"));
    }
    let deletion = repo.git(common, &["update-ref", "--no-deref", "-d", &reference, tip])?;
    if !deletion.success {
        return Err(retained(&format!(
            "could not delete proven tip {tip}: {}",
            String::from_utf8_lossy(&deletion.stderr).trim()
        )));
    }
    Ok(true)
}
