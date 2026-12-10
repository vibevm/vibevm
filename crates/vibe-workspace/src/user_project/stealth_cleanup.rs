//! Worktree deletion cleanup keeps sibling ownership and persistent lock inodes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::*;
use vibe_safefs::{ChildKind, Pinned};

/// Observe managed redirects without creating files or resolving bindings.
pub fn has_managed_redirects(worktree_top: &Path) -> bool {
    let Ok(project) = Project::open(worktree_top) else {
        return false;
    };
    NAMES.iter().any(|name| {
        project
            .read_source_bytes_bounded(name, CAP)
            .ok()
            .flatten()
            .is_some_and(|bytes| bytes.starts_with(HEADER.as_bytes()))
    })
}

/// Remove only the deleted canonical checkout's private artifacts.
pub fn cleanup_worktree_stealth_artifacts(
    settings_root: Option<&Path>,
    common_dir: &Path,
    canonical_worktree_path: &Path,
) -> Result<()> {
    let repo = Repository {
        common: common_dir.to_owned(),
        top: None,
    };
    let db = Project::open(common_dir)?;
    let info = db.dir(&["info"], true)?;
    let _exclude_lock = info.lock(".vibe-stealth-exclude.lock")?;
    exclude_locked(&repo, canonical_worktree_path, &[])?;
    let Some(settings) = settings_root else {
        return Ok(());
    };
    let Some(store) = ExternalStore::open_existing_disjoint(settings, &db)? else {
        return Ok(());
    };
    let mapping = bindings::read(&store)?;
    let identity = repo.identity()?;
    let Some(row) = mapping
        .bindings
        .iter()
        .find(|r| r.enabled && r.stealth == Some(true) && r.identities.contains(&identity))
    else {
        return Ok(());
    };
    let root = bindings::resolve_override_root(settings, row)?;
    ExternalStore::open_existing_disjoint(&root, &db)?;
    ensure!(
        !root.starts_with(canonical_worktree_path) && !canonical_worktree_path.starts_with(&root),
        "stealth root overlaps checkout"
    );
    let project = Project::open(&root)?;
    let key = checkout_key_from_canonical(canonical_worktree_path);
    if let Some(dir) = project.dir_if_present(&[".vibe", "mirrors", &key])? {
        let _lock = dir.lock(".mirror.lock")?;
        for name in project.child_names(&dir)? {
            if vibe_core::manifest::check_mount_name(&name).is_ok()
                && dir.child_kind(&name)? == Some(ChildKind::Directory)
            {
                remove_contents(&project, &dir.open_child(&name)?)?;
                project.remove_dir_if_empty(&dir, &name)?;
            }
        }
    }
    if let Some(local) = project.dir_if_present(&["vibevm", "vibespecs", "boot", "local"])? {
        project.remove_file_in(&local, &format!("STEALTH-BOOT-{key}.md"))?;
    }
    Ok(())
}
fn remove_contents(project: &Project, dir: &Pinned) -> Result<()> {
    for name in project.child_names(dir)? {
        match dir.child_kind(&name)? {
            Some(ChildKind::Directory) => {
                remove_contents(project, &dir.open_child(&name)?)?;
                project.remove_dir_if_empty(dir, &name)?;
            }
            Some(ChildKind::Regular) => {
                project.remove_file_in(dir, &name)?;
            }
            _ => {}
        }
    }
    Ok(())
}
