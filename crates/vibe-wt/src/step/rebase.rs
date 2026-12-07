//! Rebase only the selected attached branch; preserve Git conflict state.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
pub(super) fn run(p: &Path, t: Option<&str>, dry: bool) -> WtResult<Value> {
    let s = Source::get(p)?;
    idle(p)?;
    clean(p)?;
    let dest = oid(p, &target(p, t)?)?;
    let noop = ancestor(p, &dest, &s.head)?;
    let mut r = json!({"operation":"rebase","source":s.head,"branch":s.branch,"base":dest,"dry_run":dry,"noop":noop,"backup":null});
    if dry || noop {
        return Ok(r);
    }
    s.check(p)?;
    let save = backup::create(p, &s.branch, &s.head)?;
    s.check(p)?;
    git(p,&["-c","rebase.autoSquash=false","rebase","--no-autostash","--no-update-refs","--no-fork-point",&dest]).map_err(|e|error(format!("{e}; backup {save}. Check git status; if rebase is in progress use git rebase --continue or git rebase --abort")))?;
    r["backup"] = json!(save);
    r["new"] = json!(oid(p, "HEAD")?);
    Ok(r)
}
