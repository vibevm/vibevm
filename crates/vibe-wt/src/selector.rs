//! Worktree identity and port slots shared by live and preview commands.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use crate::{RepoContext, WorktreeInfo, WtError, WtResult, canonicalize_with_parents};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// Recognize a family node token, not a branch or path prefix.
/// ```
/// assert!(vibe_wt::is_node_id_token("wt12"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn is_node_id_token(s: &str) -> bool {
    s.strip_prefix("wt")
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn strip_trailing_seps(s: &str) -> &str {
    let t = s.trim_end_matches(['/', '\\']);
    if t.is_empty() && !s.is_empty() {
        &s[..1]
    } else {
        t
    }
}

pub(crate) fn local_branch_exists_strict(repo: &RepoContext, branch: &str) -> WtResult<bool> {
    let common = repo.git_common_dir.to_string_lossy();
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--no-optional-locks",
            "--git-dir",
            &common,
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )?;
    match out.status_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(WtError::Git {
            args: format!("show-ref --verify --quiet refs/heads/{branch}"),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            code: out.status_code,
        }),
    }
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "selector".into(),
        reason: reason.into(),
    }
}
fn branch_name(b: &str) -> WtResult<&str> {
    if b.is_empty() {
        Err(invalid("empty `branch:` selector; pass `branch:<name>`"))
    } else {
        Ok(b)
    }
}

/// Resolve a registered checkout without persisting discovered family nodes.
/// ```
/// use vibe_wt::resolve_worktree_selector;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn resolve_worktree_selector(
    repo: &RepoContext,
    cwd: &Path,
    raw: Option<&str>,
) -> WtResult<WorktreeInfo> {
    let s = raw.unwrap_or("@").trim();
    if s.is_empty() {
        return Err(invalid(
            "empty worktree selector; omit the argument or pass `@` for the current worktree",
        ));
    }
    let trees = repo.list_worktrees()?;
    let missing = || WtError::WorktreeNotFound { query: s.into() };
    let path = |p: &Path| trees.iter().find(|w| w.path == p).cloned();
    let branch = |b: &str| {
        trees
            .iter()
            .find(|w| w.branch.as_deref() == Some(b))
            .cloned()
    };
    let node = |id: &str| -> WtResult<Option<WorktreeInfo>> {
        let doc = crate::family::overlay_live_inventory(&crate::family::FamilyStore::new(
            &repo.git_common_dir,
        ))?;
        Ok(doc
            .nodes
            .get(id)
            .and_then(|n| path(&canonicalize_with_parents(Path::new(&n.path)))))
    };
    if s == "@" {
        return repo
            .worktree_root
            .as_deref()
            .and_then(path)
            .ok_or_else(missing);
    }
    if s == "^" {
        return branch(&repo.default_branch_with_offline(true)?.branch).ok_or_else(missing);
    }
    if let Some(id) = s.strip_prefix("id:") {
        let id = strip_trailing_seps(id);
        if id.is_empty() {
            return Err(invalid("empty `id:` selector; pass `id:<wtN>`"));
        }
        return node(id)?.ok_or_else(missing);
    }
    if let Some(b) = s.strip_prefix("branch:") {
        let b = branch_name(b)?;
        if let Some(wt) = branch(b) {
            return Ok(wt);
        }
        if crate::git::validate_branch_name(b).is_ok() && local_branch_exists_strict(repo, b)? {
            return Err(WtError::BranchNotCheckedOut { branch: b.into() });
        }
        return Err(missing());
    }
    if let Some(p) = s.strip_prefix("path:") {
        if p.is_empty() {
            return Err(invalid("empty `path:` selector; pass `path:<dir>`"));
        }
        return path(&canonicalize_with_parents(
            &cwd.join(strip_trailing_seps(p)),
        ))
        .ok_or_else(missing);
    }
    let q = strip_trailing_seps(s);
    let b = branch(q);
    let candidate = cwd.join(q);
    let p = path(&canonicalize_with_parents(&candidate));
    if is_node_id_token(q)
        && let Some(w) = node(q)?
    {
        let local = local_branch_exists_strict(repo, q)?;
        let exists = match std::fs::symlink_metadata(&candidate) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(WtError::io(candidate, e)),
        };
        if local || exists || p.is_some() {
            return Err(invalid(format!(
                "ambiguous selector `{q}` collides with an existing branch or path; disambiguate with `id:{q}`, `branch:{q}`, or `path:{q}`"
            )));
        }
        return Ok(w);
    }
    if let (Some(a), Some(b)) = (&b, &p)
        && a.path != b.path
    {
        return Err(invalid(format!(
            "ambiguous selector `{q}` matches multiple worktrees; disambiguate with `branch:{q}` or `path:{q}`"
        )));
    }
    if let Some(wt) = b.or(p) {
        return Ok(wt);
    }
    if crate::git::validate_branch_name(q).is_ok() && local_branch_exists_strict(repo, q)? {
        return Err(WtError::BranchNotCheckedOut { branch: q.into() });
    }
    Err(WtError::WorktreeNotFound { query: q.into() })
}

pub(crate) fn switch_target_name(raw: &str) -> WtResult<&str> {
    if raw.starts_with("id:") || raw.starts_with("path:") {
        return Err(invalid(
            "creating a branch requires a branch name, not an id or path",
        ));
    }
    raw.strip_prefix("branch:").map_or(Ok(raw), branch_name)
}
// A missing explicit branch can be opened; missing IDs and paths cannot.
pub(crate) fn switch_target(
    repo: &RepoContext,
    cwd: &Path,
    trees: &[WorktreeInfo],
    raw: &str,
    default: &str,
    create: bool,
) -> WtResult<(String, Option<WorktreeInfo>)> {
    if let Some(b) = raw.strip_prefix("branch:") {
        let b = branch_name(b)?;
        let hit = trees
            .iter()
            .find(|w| !create && w.branch.as_deref() == Some(b))
            .cloned();
        return Ok((b.into(), hit));
    }
    let explicit = raw.starts_with("id:") || raw.starts_with("path:");
    if create && explicit {
        return Err(invalid(
            "creating a branch requires a branch name, not an id or path",
        ));
    }
    let name = if raw == "^" { default } else { raw };
    if !create {
        match resolve_worktree_selector(repo, cwd, Some(raw)) {
            Ok(w) => return Ok((name.into(), Some(w))),
            Err(WtError::WorktreeNotFound { .. } | WtError::BranchNotCheckedOut { .. })
                if !explicit => {}
            Err(e) => return Err(e),
        }
    }
    Ok((name.into(), None))
}

pub(crate) fn unlocked_slot_map(repo: &RepoContext) -> BTreeMap<PathBuf, u32> {
    crate::SlotAllocator::new(
        &repo.git_common_dir,
        &repo.repo_name,
        crate::DEFAULT_PORT_STRIDE,
    )
    .list_unlocked()
    .unwrap_or_default()
    .into_iter()
    .map(|r| (r.path, r.slot))
    .collect()
}
/// Use allocated slots first; only the non-bare primary has a virtual slot.
/// ```
/// use vibe_wt::resolve_effective_port_slot;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn resolve_effective_port_slot(
    repo: &RepoContext,
    allocated_slots: &BTreeMap<PathBuf, u32>,
    worktree_path: &Path,
) -> Option<u32> {
    allocated_slots
        .get(&canonicalize_with_parents(worktree_path))
        .or_else(|| allocated_slots.get(worktree_path))
        .copied()
        .or_else(|| {
            (!repo.is_bare && crate::ops_remove::gates::is_main_worktree(repo, worktree_path))
                .then_some(0)
        })
}
