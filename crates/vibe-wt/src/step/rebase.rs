//! Rebase only the selected attached branch; preserve Git conflict state.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
pub(super) fn run(p: &Path, t: Option<&str>, dry: bool) -> WtResult<Value> {
    let s = Source::get(p)?;
    idle(p)?;
    clean(p)?;
    let target_name = target(p, t)?;
    let dest = oid(p, &target_name)?;
    let noop = ancestor(p, &dest, &s.head)?;
    let mut r = json!({"operation":"rebase","source":s.head,"branch":s.branch,"base":dest,"dry_run":dry,"noop":noop,"backup":null});
    if dry || noop {
        return Ok(r);
    }
    s.check(p)?;
    use crate::ops_journal::*;
    let repo = crate::RepoContext::discover(p)?;
    let common = &repo.git_common_dir;
    let jlock = acquire_journal_lock(common)?;
    let save = backup::create(p, &s.branch, &s.head)?;
    s.check(p)?;
    crate::local_history::hooks::before_worktree_mutation(
        common,
        p,
        &crate::WtEnv::from_process(),
        None,
        crate::local_history::HistoryReason::BeforeRebase,
        Some("rebase"),
    );
    git(p,&["-c","rebase.autoSquash=false","rebase","--no-autostash","--no-update-refs","--no-fork-point",&dest]).map_err(|e|error(format!("{e}; backup {save}. Check git status; if rebase is in progress use git rebase --continue or git rebase --abort")))?;
    r["backup"] = json!(save);
    let new = oid(p, "HEAD")?;
    let mut entry = JournalEntry::new(JournalVerb::Rebase, true, format!("rebase `{}`", s.branch));
    entry.branch = Some(s.branch.clone());
    entry.worktree_path = Some(crate::canonicalize_with_parents(p));
    entry.before_oid = Some(s.head.clone());
    entry.after_oid = Some(new.clone());
    entry.target_branch = Some(target_name);
    entry.backup_refs.push(save.clone());
    let id = append_entry_locked(common, &jlock, &entry).map_err(|e| {
        post_mutation_journal_err(
            "rebase",
            &format!("branch `{}`", s.branch),
            &s.head,
            &new,
            &save,
            e,
        )
    })?;
    r["undo_id"] = json!(id);
    r["new"] = json!(new);
    Ok(r)
}
