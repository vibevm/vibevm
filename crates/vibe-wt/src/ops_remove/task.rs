#![deny(unsafe_code)]
use super::*;
use crate::recipe::{LIMIT, digest, invalid, storage, task::TaskFolder};
use std::fs;

// The manifest lives in a writable workspace; never take deletion authority from it.
fn receipt(root: &Path, state: &Path) -> WtResult<PathBuf> {
    let id = crate::standby::identity(root).map_err(|e| WtError::io(root, e))?;
    let key = digest(&serde_json::to_vec(&(root, id)).map_err(|_| invalid("task identity"))?);
    Ok(state.join("task-folders").join(format!("{key}.json")))
}

pub(crate) fn record(root: &Path, state: &Path, task: &TaskFolder) -> WtResult<()> {
    let root = root.canonicalize().map_err(|e| WtError::io(root, e))?;
    let path = receipt(&root, state)?;
    let data = serde_json::to_string(task).map_err(|_| invalid("task manifest"))?;
    storage::atomic(&path, &data, true, None, LIMIT)
}

pub(super) fn remove(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
    notify: Option<&OnRemoved>,
) -> WtResult<Option<RemoveReport>> {
    let root = match opts.target.as_deref() {
        None | Some("@") => cwd.to_owned(),
        Some(path) => cwd.join(path),
    };
    let manifest = root.join(".task-folder.json");
    if manifest.symlink_metadata().is_err() || root.join(".git").symlink_metadata().is_ok() {
        return Ok(None);
    }
    storage::guard(&root)?;
    let root = root.canonicalize().map_err(|e| WtError::io(&root, e))?;
    if !opts.yes
        || opts.recursive
        || opts.reparent
        || opts.force_delete
        || controls.is_some_and(|c| c.strict_locks || c.reap || c.kill_holders)
    {
        return Err(invalid(
            "task folder removal requires --yes and retains all branches; unsupported removal controls",
        ));
    }
    let state = env
        .vibe_settings
        .as_deref()
        .ok_or_else(|| invalid("missing settings root"))?;
    let path = receipt(&root, state)?;
    let _lock = storage::lock(&path)?;
    let data = storage::read(&path, LIMIT)?.ok_or_else(|| invalid("unregistered task folder"))?;
    if storage::read(&manifest, LIMIT)?.as_ref() != Some(&data) {
        return Err(invalid("task manifest changed"));
    }
    let mut task: TaskFolder =
        serde_json::from_str(&data).map_err(|_| invalid("invalid task manifest"))?;
    for member in &task.members {
        storage::guard(&member.source)?;
        storage::guard(&member.path)?;
        if !member
            .path
            .strip_prefix(&root)
            .is_ok_and(crate::secret_filter::is_safe_relative_path)
            || member.path.canonicalize().ok().as_ref() != Some(&member.path)
        {
            return Err(invalid("invalid companion location"));
        }
    }
    if let Err(e) = task.teardown_companions() {
        // Recovery can recreate a worktree with a new gitfile identity.
        let updated = serde_json::to_string(&task).map_err(|_| invalid("task manifest"))?;
        if updated != data {
            storage::atomic(&manifest, &updated, false, Some(&data), LIMIT)?;
            storage::atomic(&path, &updated, true, Some(&data), LIMIT)?;
        }
        return Err(e);
    }
    fs::remove_file(&manifest).map_err(|e| WtError::io(&manifest, e))?;
    fs::remove_file(&path).map_err(|e| WtError::io(&path, e))?;
    for m in &task.members {
        if let Some(notify) = notify {
            notify(&m.path, &[]);
        }
        for p in m.path.ancestors().skip(1).take_while(|p| *p != root) {
            let _ = fs::remove_dir(p);
        }
    }
    // Never recursively delete loose work, including links whose sources may be gone.
    let mut preserved_outside_git = vec![];
    if fs::remove_dir(&root).is_err() {
        preserved_outside_git.push(root.display().to_string());
    }
    Ok(Some(RemoveReport {
        worktree_path: root,
        branch: Some(task.branch),
        branch_deleted: false,
        backup_ref: None,
        reclaimed_slot: None,
        cd_path: None,
        foreground_drained: true,
        undo_id: None,
        trash_id: None,
        retain_until_epoch_secs: None,
        removed_nodes: vec![],
        reparent_rehydrated: vec![],
        reparent_missing: vec![],
        preserved_outside_git,
        purged_immediately: true,
        unmerged_branch: None,
        cancelled_hook_runs: vec![],
    }))
}
