//! Build an equivalent tree commit and compare-and-swap only the source ref.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::io::{IsTerminal, Write};
pub(super) fn run(
    p: &Path,
    t: Option<&str>,
    keep: bool,
    message: Option<&str>,
    edit: bool,
    dry: bool,
    policy: DisplayPolicy,
) -> WtResult<Value> {
    let s = Source::get(p)?;
    idle(p)?;
    clean(p)?;
    if edit
        && (!policy.allows_prompt()
            || !std::io::stdin().is_terminal()
            || !std::io::stderr().is_terminal())
    {
        return Err(error(
            "--edit needs an interactive terminal; supply -m instead",
        ));
    }
    let target_name = target(p, t)?;
    let dest = oid(p, &target_name)?;
    let base = git(p, &["merge-base", "--all", &dest, &s.head])?;
    if base.lines().count() != 1 {
        return Err(error("ambiguous merge base"));
    }
    let range = format!("{base}..{}", s.head);
    if !git(p, &["rev-list", "--merges", "--max-count=1", &range])?.is_empty() {
        return Err(error("squash requires a linear range"));
    }
    let commits = git(p, &["rev-list", "--reverse", &range])?;
    let n = commits.lines().count();
    let mut r = json!({"operation":"squash","branch":s.branch,"source":s.head,"base":base,"count":n,"dry_run":dry,"backup":null});
    if dry || n < 2 {
        return Ok(r);
    }
    let msg = if let Some(m) = message {
        m.to_owned()
    } else {
        let mut messages = vec![];
        for c in commits.lines().filter(|c| !keep || *c == s.head) {
            let out = run_git(
                p,
                &["show", "-s", "--no-show-signature", "--format=%B", c],
                &[],
                None,
            )?;
            if !out.success {
                return Err(error("could not read commit message"));
            }
            messages.push(
                String::from_utf8(out.stdout)
                    .map_err(|_| error("unsupported message encoding; supply -m"))?
                    .trim_end_matches('\n')
                    .to_owned(),
            )
        }
        messages.join("\n\n")
    };
    let mut file = tempfile::Builder::new()
        .suffix(".txt")
        .tempfile()
        .map_err(|e| WtError::io(p, e))?;
    file.write_all(msg.as_bytes())
        .map_err(|e| WtError::io(p, e))?;
    if edit {
        let editor = git(p, &["var", "GIT_EDITOR"])?;
        let mut c = Command::new("sh");
        let status = c
            .arg("-c")
            .arg(format!("{editor} \"$@\""))
            .arg("editor")
            .arg(file.path())
            .status()
            .map_err(|e| WtError::io(file.path(), e))?;
        if !status.success() {
            return Err(error("editor cancelled"));
        }
    }
    if std::fs::read_to_string(file.path())
        .map_err(|e| WtError::io(file.path(), e))?
        .trim()
        .is_empty()
    {
        return Err(error("empty squash message"));
    }
    let tree = git(p, &["rev-parse", &format!("{}^{{tree}}", s.head)])?;
    s.check(p)?;
    clean(p)?;
    use crate::ops_journal::*;
    let repo = crate::RepoContext::discover(p)?;
    let common = &repo.git_common_dir;
    let jlock = acquire_journal_lock(common)?;
    let save = backup::create(p, &s.branch, &s.head)?;
    let output = command(p)
        .args(["commit-tree", &tree, "-p", &base, "-F"])
        .arg(file.path())
        .output()
        .map_err(|e| WtError::io(p, e))?;
    if !output.status.success() {
        return Err(error(String::from_utf8_lossy(&output.stderr)));
    }
    let new = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    s.check(p)?;
    git(
        p,
        &[
            "update-ref",
            "--no-deref",
            &format!("refs/heads/{}", s.branch),
            &new,
            &s.head,
        ],
    )?;
    let mut entry = JournalEntry::new(JournalVerb::Squash, true, format!("squash `{}`", s.branch));
    entry.branch = Some(s.branch.clone());
    entry.worktree_path = Some(crate::canonicalize_with_parents(p));
    entry.before_oid = Some(s.head.clone());
    entry.after_oid = Some(new.clone());
    entry.target_branch = Some(target_name);
    entry.backup_refs.push(save.clone());
    let id = append_entry_locked(common, &jlock, &entry).map_err(|e| {
        post_mutation_journal_err(
            "squash",
            &format!("branch `{}`", s.branch),
            &s.head,
            &new,
            &save,
            e,
        )
    })?;
    r["undo_id"] = json!(id);
    r["new"] = json!(new);
    r["backup"] = json!(save);
    Ok(r)
}
