//! Independently callable Git steps. Reports carry plain and structured results.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod backup;
mod diff;
mod push;
mod rebase;
mod squash;
use crate::{
    WtError, WtResult,
    cli::StepSubcommand,
    display::DisplayPolicy,
    git::{INHERITED_GIT_PATH_VARS, run_git, validate_branch_name},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
fn error(s: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "step".into(),
        reason: s.into(),
    }
}
fn command(p: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(p)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0");
    for key in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(key);
    }
    cmd
}
fn git(p: &Path, args: &[&str]) -> WtResult<String> {
    let o = run_git(
        p,
        args,
        &[("GIT_OPTIONAL_LOCKS", std::ffi::OsStr::new("0"))],
        None,
    )?;
    if !o.success {
        return Err(error(String::from_utf8_lossy(&o.stderr)));
    }
    Ok(o.stdout_trimmed())
}
fn oid(p: &Path, r: &str) -> WtResult<String> {
    git(
        p,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{r}^{{commit}}"),
        ],
    )
}
fn branch(p: &Path) -> WtResult<String> {
    let full = git(p, &["symbolic-ref", "--quiet", "HEAD"])
        .map_err(|_| error("requires an attached branch"))?;
    full.strip_prefix("refs/heads/")
        .map(str::to_owned)
        .ok_or_else(|| error("HEAD is not a local branch"))
}
fn target(p: &Path, r: Option<&str>) -> WtResult<String> {
    if let Some(r) = r.filter(|r| *r != "^") {
        if r == "@" {
            return branch(p);
        }
        if matches!(r, "@{u}" | "@{upstream}") {
            return git(p, &["rev-parse", "--abbrev-ref", "@{upstream}"]);
        }
        if r == "-" {
            return git(p, &["rev-parse", "--abbrev-ref", "@{-1}"]);
        }
        if let Some(b) = r.strip_prefix("branch:") {
            if b.is_empty() {
                return Err(error("empty branch selector"));
            }
            return Ok(b.into());
        }
        if r.starts_with("id:")
            || r.starts_with("path:")
            || crate::is_node_id_token(crate::selector::strip_trailing_seps(r))
        {
            return crate::git::audit::without_preview_writes(|| {
                let repo = crate::RepoContext::discover(p)?;
                crate::resolve_worktree_selector(&repo, p, Some(r))?
                    .branch
                    .ok_or_else(|| error("selected worktree has detached HEAD"))
            });
        }
        return Ok(r.into());
    }
    if let Ok(name) = git(p, &["config", "--get", "vwt.default-branch"]) {
        return Ok(name);
    }
    if let Ok(r) = git(p, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        && let Some(n) = r.strip_prefix("origin/")
    {
        return Ok(n.into());
    }
    for n in ["main", "master"] {
        if oid(p, &format!("refs/heads/{n}")).is_ok() {
            return Ok(n.into());
        }
    }
    Err(error(
        "cannot determine local default branch; supply a target",
    ))
}
fn clean(p: &Path) -> WtResult<()> {
    if !git(
        p,
        &[
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain=v1",
            "--untracked-files=normal",
            "--ignore-submodules=none",
        ],
    )?
    .is_empty()
    {
        return Err(error(
            "working tree or index is dirty; commit or stash changes first",
        ));
    }
    Ok(())
}
fn idle(p: &Path) -> WtResult<()> {
    let dir = PathBuf::from(git(p, &["rev-parse", "--absolute-git-dir"])?);
    for mark in [
        "MERGE_HEAD",
        "rebase-apply",
        "rebase-merge",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "sequencer",
        "BISECT_LOG",
    ] {
        if dir
            .join(mark)
            .try_exists()
            .map_err(|e| WtError::io(&dir, e))?
        {
            return Err(error("finish or abort the in-progress Git operation first"));
        }
    }
    Ok(())
}
struct Source {
    branch: String,
    head: String,
}
impl Source {
    fn get(p: &Path) -> WtResult<Self> {
        let branch = branch(p)?;
        let head = oid(p, "HEAD")?;
        Ok(Self { branch, head })
    }
    fn check(&self, p: &Path) -> WtResult<()> {
        if branch(p)? != self.branch || oid(p, "HEAD")? != self.head {
            return Err(error("source branch changed since preflight"));
        }
        Ok(())
    }
}
fn ancestor(p: &Path, a: &str, b: &str) -> WtResult<bool> {
    let o = run_git(p, &["merge-base", "--is-ancestor", a, b], &[], None)?;
    match o.status_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(error(String::from_utf8_lossy(&o.stderr))),
    }
}

/// Run one B12 operation against `cwd`, returning a single serializable report.
/// The caller controls rendering; `Plain` and `Json` never launch an editor.
/// ```
/// use vibe_wt::{cli::StepSubcommand,display::DisplayPolicy,step::run};
/// let d=tempfile::tempdir()?;
/// let step=StepSubcommand::Rebase{target:None,dry_run:true};
/// assert!(run(d.path(),&step,DisplayPolicy::Plain).is_err());
/// # Ok::<(),std::io::Error>(())
/// ```
pub fn run(cwd: &Path, op: &StepSubcommand, policy: DisplayPolicy) -> WtResult<Value> {
    use StepSubcommand::*;
    let mut result = match op {
        Diff {
            target: t,
            base,
            stat,
            files,
            working_tree: _,
            committed,
            dry_run,
        } => diff::run(
            cwd,
            t.as_deref(),
            base.as_deref(),
            *stat,
            *files,
            *committed,
            *dry_run,
        ),
        Rebase { target: t, dry_run } => rebase::run(cwd, t.as_deref(), *dry_run),
        Squash {
            target: t,
            keep_message,
            message,
            edit,
            dry_run,
        } => squash::run(
            cwd,
            t.as_deref(),
            *keep_message,
            message.as_deref(),
            *edit,
            *dry_run,
            policy,
        ),
        Push(a) => push::run(cwd, a, false),
        Publish(a) => push::run(cwd, a, true),
        _ => Err(error("operation is not a B12 Git step")),
    }?;
    result["schema_version"] = json!(1);
    Ok(result)
}
