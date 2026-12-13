//! Resolve family targets without silently redirecting an orphan to the default branch.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use crate::{RepoContext, WtResult};
use std::path::Path;

pub(crate) fn at_path<'a>(doc: &'a FamilyDocument, path: &Path) -> WtResult<&'a FamilyNode> {
    let path = inventory::path_text(path)?;
    doc.nodes
        .values()
        .find(|n| n.path == path)
        .ok_or_else(|| invalid(format!("worktree {path} is not a live family node")))
}

pub(crate) fn omitted(repo: &RepoContext, source: &Path, default: &str) -> WtResult<String> {
    let store = FamilyStore::new(&repo.git_common_dir);
    let doc = reconcile(&store)?;
    omitted_in_doc(repo, &doc, source, default, false)
}
pub(crate) fn omitted_in_doc(
    repo: &RepoContext,
    doc: &FamilyDocument,
    source: &Path,
    default: &str,
    quiet_reparent_notice: bool,
) -> WtResult<String> {
    let n = at_path(doc, source)?;
    if matches!(
        n.transfer_mode,
        TransferMode::Root | TransferMode::Discovered
    ) && n.reparented_from.is_none()
        && n.parent_id.as_deref().is_none_or(|id| id == "wt0")
    {
        return Ok(default.into());
    }
    let error =
        || invalid("family parent is missing, detached or unborn; pass an explicit --target");
    let p = n
        .parent_id
        .as_ref()
        .and_then(|id| doc.nodes.get(id))
        .ok_or_else(error)?;
    let branch = p.branch.as_ref().ok_or_else(error)?;
    let path = Path::new(&p.path);
    if repo
        .git_checked(path, &["symbolic-ref", "--quiet", "HEAD"])
        .ok()
        != Some(format!("refs/heads/{branch}"))
        || crate::branch_oid(repo, branch).is_err()
    {
        return Err(error());
    }
    if !quiet_reparent_notice && let Some(old) = &n.reparented_from {
        eprintln!("family parent changed from {old} to {}", p.id);
    }
    Ok(branch.clone())
}

pub(crate) fn nonleaf(doc: &FamilyDocument, path: &Path) -> WtResult<bool> {
    let node = at_path(doc, path)?;
    Ok(doc
        .nodes
        .values()
        .any(|n| n.parent_id.as_ref() == Some(&node.id)))
}

pub(crate) fn verify_oid(repo: &RepoContext, branch: &str, expected: Option<&str>) -> WtResult<()> {
    if let Some(pin) = expected
        && crate::branch_oid(repo, branch)? != pin
    {
        return Err(invalid(format!(
            "target OID changed for {branch}; expected {pin}"
        )));
    }
    Ok(())
}
