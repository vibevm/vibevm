//! Collect local metadata before entering the sandbox. Never fetch, reserve a slot or run hooks.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::{
    cli::EvalArgs,
    config::ResolvedConfig,
    error::WtResult,
    git::{RepoContext, run_git, validate_branch_name},
};
use serde_json::{Value, json};
use std::path::Path;

/// Evaluate CLI arguments against local repository metadata plus trusted operation-specific
/// inputs (`vars`, `agent`, `base`, `target`, `pr_number`, `pr_url`, `hook_type`, `hook_name`).
/// Absent metadata stays undefined. No config, slot or approval records are written.
///
/// ```
/// let _eval = vibe_wt::template::eval_repository_template;
/// ```
pub fn eval_repository_template(
    args: &EvalArgs,
    repo: &RepoContext,
    cwd: &Path,
    config: &ResolvedConfig,
    extra: &Value,
) -> WtResult<String> {
    let mut vars = json!({"repo":repo.repo_name,"repo_root":repo.repo_root,"repo_path":repo.repo_root,"git_common_dir":repo.git_common_dir,"cwd":cwd,"link_mode":config.default_link_mode,"vars":{}});
    for name in [
        "vars",
        "agent",
        "base",
        "target",
        "pr_number",
        "pr_url",
        "hook_type",
        "hook_name",
    ] {
        if let Some(v) = extra.get(name) {
            vars[name] = v.clone();
        }
    }
    let query = |args: &[&str]| -> WtResult<Option<String>> {
        let r = run_git(cwd, args, &[], None)?;
        Ok(r.success
            .then(|| r.stdout_trimmed())
            .filter(|s| !s.is_empty()))
    };
    let branch = if let Some(b) = &args.branch {
        validate_branch_name(b)?;
        Some(b.clone())
    } else {
        query(&["symbolic-ref", "--short", "-q", "HEAD"])?
    };
    let reference = branch
        .as_ref()
        .map(|b| format!("refs/heads/{b}"))
        .unwrap_or_else(|| "HEAD".into());
    let trees = repo.list_worktrees()?;
    if !repo.is_bare
        && let Some(p) = trees
            .iter()
            .find(|w| crate::ops_remove::gates::is_main_worktree(repo, &w.path))
    {
        vars["primary_worktree_path"] = json!(p.path);
    }
    let worktree = if args.branch.is_some() {
        trees
            .iter()
            .find(|t| t.branch.is_some() && t.branch == branch)
            .map(|w| &w.path)
    } else {
        repo.worktree_root.as_ref()
    };
    if let Some(p) = worktree {
        vars["worktree_path"] = json!(p);
        if let Some(name) = p.file_name() {
            vars["worktree_name"] = json!(name.to_string_lossy());
        }
    }
    if let Some(b) = &branch {
        vars["branch"] = json!(b);
    }
    if let Some(slot) = args.slot.or_else(|| {
        worktree.and_then(|p| {
            crate::resolve_effective_port_slot(repo, &crate::selector::unlocked_slot_map(repo), p)
        })
    }) {
        vars["slot"] = json!(slot);
        vars["port_offset"] = json!(slot.saturating_mul(config.port_stride.into()));
    }
    for (name, args) in [
        (
            "commit",
            vec!["rev-parse", "--verify", "--end-of-options", &reference],
        ),
        (
            "short_commit",
            vec![
                "rev-parse",
                "--verify",
                "--short",
                "--end-of-options",
                &reference,
            ],
        ),
        (
            "upstream",
            vec!["for-each-ref", "--format=%(upstream:short)", &reference],
        ),
    ] {
        if let Some(v) = query(&args)? {
            vars[name] = json!(v);
        }
    }
    let remote = if let Some(b) = &branch {
        query(&["config", "--get", &format!("branch.{b}.remote")])?
    } else {
        None
    };
    let remote = remote.unwrap_or_else(|| "origin".into());
    if let Some(raw) = query(&["config", "--get", &format!("remote.{remote}.url")])? {
        vars["remote"] = json!(remote);
        if let Some((safe, path)) = safe_remote(&raw) {
            vars["remote_url"] = json!(safe);
            let mut parts = path
                .trim_end_matches('/')
                .trim_end_matches(".git")
                .rsplit('/');
            if let Some(name) = parts.next() {
                vars["remote_repo"] = json!(name);
            }
            if let Some(owner) = parts.next().filter(|s| !s.is_empty()) {
                vars["owner"] = json!(owner);
            }
        }
    }
    if let Some(head) = query(&[
        "symbolic-ref",
        "--short",
        "-q",
        &format!("refs/remotes/{remote}/HEAD"),
    ])? {
        vars["default_branch"] = json!(head.strip_prefix(&format!("{remote}/")).unwrap_or(&head));
    } else if let Some(first) = trees.first().and_then(|w| w.branch.as_deref()) {
        vars["default_branch"] = json!(first);
    }
    super::eval_template(&args.template, args.context, &vars, "CLI", "template")
}
fn safe_remote(raw: &str) -> Option<(String, String)> {
    if let Ok(mut u) = url::Url::parse(raw) {
        if !matches!(u.scheme(), "https" | "http" | "ssh" | "git" | "file") {
            return None;
        }
        u.set_query(None);
        u.set_fragment(None);
        let _ = u.set_password(None);
        let _ = u.set_username("");
        return Some((u.to_string(), u.path().into()));
    }
    let (host, path) = raw.split_once(':')?;
    let host = host.rsplit('@').next()?;
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
        || path.contains(['?', '#', '@'])
    {
        return None;
    }
    Some((format!("{host}:{path}"), path.into()))
}
