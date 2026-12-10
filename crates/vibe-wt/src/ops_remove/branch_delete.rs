//! Ordinary deletion consumes the source tip from the integration proof, not a fresh tip.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use crate::{
    RepoContext, WtError, WtResult, git::integration::check_branch_integration,
    validate_branch_name,
};

pub(super) fn maybe_delete_branch(
    repo: &RepoContext,
    branch: &str,
    default_branch: &str,
    force_delete: bool,
) -> WtResult<bool> {
    if branch == default_branch && !force_delete {
        return Ok(false);
    }
    validate_branch_name(branch)?;
    let common = &repo.git_common_dir;
    if force_delete {
        return Ok(repo
            .git(
                common,
                &[
                    "--git-dir",
                    &common.to_string_lossy(),
                    "branch",
                    "-D",
                    "--end-of-options",
                    branch,
                ],
            )?
            .success);
    }
    let proof = check_branch_integration(repo, branch, default_branch)?;
    if !proof.is_integrated() {
        return Ok(false);
    }
    let retained = |reason: &str| WtError::SafetyGate {
        gate: "branch-delete".into(),
        path: common.clone(),
        reason: format!("branch `{branch}` retained: {reason}"),
    };
    let tip = proof
        .source_oid
        .as_deref()
        .ok_or_else(|| retained("no proven source OID"))?;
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
    let deletion = repo.git(common, &["update-ref", "--no-deref", "-d", &reference, tip])?;
    if !deletion.success {
        return Err(retained(&format!(
            "could not delete proven tip {tip}: {}",
            String::from_utf8_lossy(&deletion.stderr).trim()
        )));
    }
    Ok(true)
}
