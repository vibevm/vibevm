#![deny(unsafe_code)]
use super::{StatusBranchState, StatusDirtyState, StatusReport};

pub(crate) fn quote_arg_str(raw: &str) -> String {
    if !raw.is_empty()
        && !raw.starts_with('-')
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':'))
    {
        raw.into()
    } else {
        format!("'{}'", raw.replace('\'', "'\\''"))
    }
}
fn step_branch_arg(b: &str) -> String {
    if crate::is_node_id_token(crate::selector::strip_trailing_seps(b))
        || b.starts_with("id:")
        || b.starts_with("path:")
        || matches!(b, "@" | "^" | "-" | "@{u}" | "@{upstream}")
    {
        quote_arg_str(&format!("branch:{b}"))
    } else {
        quote_arg_str(b)
    }
}
fn merge_target_arg(b: &str) -> String {
    quote_arg_str(b)
}

/// Suggest one next action in the selected checkout.
/// ```
/// use vibe_wt::ops_inspect::*;
/// assert!(next_step_hint(&StatusReport::default()).contains("cd <repo>"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn next_step_hint(s: &StatusReport) -> String {
    if !s.in_repository {
        return "run `cd <repo>` to enter a Git repository, or `vwt --help` for commands".into();
    }
    let Some(path) = s.worktree_path.as_deref() else {
        return "run `vwt list` to see worktrees, or `vwt switch -c <branch>` to create one".into();
    };
    let q = quote_arg_str(&path.to_string_lossy());
    let current = s.is_selected_current;
    let short_sel = (!current)
        .then_some(s.unambiguous_selector.as_deref())
        .flatten()
        .map(quote_arg_str);
    let prefix = |cmd: &str| {
        if current {
            cmd.to_owned()
        } else {
            format!("{cmd} -C {q}")
        }
    };
    let git = prefix("git");
    let vwt = prefix("vwt");
    if let Some(op) = &s.git_operation_in_progress {
        return if op == "bisect" {
            format!("git bisect in progress; inspect state or run `{git} bisect reset` to finish")
        } else {
            format!("git {op} in progress; resolve conflicts or run `{git} {op} --abort`")
        };
    }
    if let Some(l) = &s.active_lease {
        return if current {
            format!(
                "agent `{}` is active here; run `vibe agent {} +child` to work in a child folder",
                l.agent, l.agent
            )
        } else {
            format!(
                "agent `{}` is active in `{}`; wait for it to exit or run `vwt switch {}` after release",
                l.agent,
                path.display(),
                short_sel.as_deref().unwrap_or(&q)
            )
        };
    }
    if let StatusBranchState::Unborn { branch } = &s.branch_state {
        return format!("unborn branch `{branch}`; create an initial commit with `{git} commit`");
    }
    match &s.dirty_state {
        StatusDirtyState::Dirty { count, .. } => {
            if let Some(sel) = &short_sel {
                return format!(
                    "{}; run `vwt switch {sel}` then `vwt diff` to review uncommitted changes or commit before integrating",
                    crate::display::count_noun(*count, "uncommitted change", "uncommitted changes")
                );
            }
            return format!(
                "{}; run `{vwt} diff` to review uncommitted changes or commit before integrating",
                crate::display::count_noun(
                    *count as usize,
                    "uncommitted change",
                    "uncommitted changes"
                )
            );
        }
        StatusDirtyState::Unknown { .. } => {
            return format!(
                "external Git filter configured; run `{git} status` to verify uncommitted changes before integrating or removing"
            );
        }
        StatusDirtyState::Clean => {}
    }
    let fallback = "run `vwt switch` to pick or create a worktree, or `vwt --help` for commands";
    if s.is_primary {
        return fallback.into();
    }
    if matches!(s.branch_state, StatusBranchState::Detached { .. }) {
        return if current {
            "detached HEAD; run `git switch -c <branch>` to save commits on a branch, or `vwt switch ^` to return".into()
        } else {
            format!("detached HEAD; run `{git} switch -c <branch>` to save commits on a branch")
        };
    }
    let branch = s.effective_target.as_deref().unwrap_or("main");
    let local = s
        .effective_target_ref
        .as_deref()
        .is_none_or(|r| r == format!("refs/heads/{branch}"));
    let full = s.effective_target_ref.as_deref().unwrap_or(branch);
    let display = if local {
        branch
    } else {
        full.strip_prefix("refs/remotes/").unwrap_or(full)
    };
    if s.integrated_into_target {
        return if current {
            format!(
                "integrated into `{display}`; run `vwt remove` to move this folder to trash or `vwt switch ^` to return"
            )
        } else {
            let arg = short_sel
                .clone()
                .unwrap_or_else(|| quote_arg_str(&format!("path:{}", path.to_string_lossy())));
            format!(
                "integrated into `{display}`; run `vwt remove {arg}` to move that folder to trash"
            )
        };
    }
    let (ahead, behind) = (s.ahead_of_target, s.behind_target);
    if ahead == 0 {
        return fallback.into();
    }
    if behind > 0 {
        return if local {
            if let Some(sel) = &short_sel {
                return format!(
                    "diverged from `{display}` (+{ahead}/-{behind}); run `vwt switch {sel}` then `vwt rebase {}` or `vwt merge --rebase --target {}`",
                    step_branch_arg(branch),
                    merge_target_arg(branch)
                );
            }
            format!(
                "diverged from `{display}` (+{ahead}/-{behind}); run `{vwt} rebase {}` or `{vwt} merge --rebase --target {}`",
                step_branch_arg(branch),
                merge_target_arg(branch)
            )
        } else {
            format!(
                "diverged from `{display}` (+{ahead}/-{behind}); run `{git} rebase {}` or fast-forward local `{branch}` first",
                quote_arg_str(full)
            )
        };
    }
    let commits = crate::display::count_noun(ahead as usize, "commit", "commits");
    if local {
        if let Some(sel) = &short_sel {
            return format!(
                "{commits} ahead of `{display}`; run `vwt switch {sel}` then `vwt merge --target {}` (or `vwt diff {}` to review)",
                merge_target_arg(branch),
                step_branch_arg(branch)
            );
        }
        format!(
            "{commits} ahead of `{display}`; run `{vwt} merge --target {}` to integrate or `{vwt} diff {}` to review",
            merge_target_arg(branch),
            step_branch_arg(branch)
        )
    } else {
        if let Some(sel) = &short_sel {
            return format!(
                "{commits} ahead of `{display}`; run `vwt switch {sel}` then `vwt diff --base {}` to review or fast-forward local `{branch}` before merging",
                quote_arg_str(full)
            );
        }
        format!(
            "{commits} ahead of `{display}`; run `{vwt} diff --base {}` to review or fast-forward local `{branch}` before merging",
            quote_arg_str(full)
        )
    }
}
