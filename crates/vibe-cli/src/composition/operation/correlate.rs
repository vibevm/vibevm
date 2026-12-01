//! Best-effort attribution of a Busy diagnostic, never a recovery decision.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#BUSY-HOLDER-ENVELOPE");

use super::{all, record_home};
use chrono::DateTime;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
use vibe_lifecycle::LeaseHolder;
use vibe_safefs::Project;
use vibe_wire::generated::operation_record::{OperationRecord, State};

pub(crate) fn running_id(holder: &LeaseHolder, root: &Path) -> Option<String> {
    if holder.machine != LeaseHolder::current().machine || holder.pid == 0 {
        return None;
    }
    let acquired = DateTime::parse_from_rfc3339(&holder.started).ok()?;
    let home = record_home()?;
    let project = Project::open(home).ok()?;
    let root = root.canonicalize().ok()?;
    let mut found = None;
    for r in all(home).ok()? {
        if r.state != State::Running
            || r.pid != holder.pid
            || r.machine != holder.machine
            || DateTime::parse_from_rfc3339(&r.started).ok()? > acquired
            || install_target(&r).as_ref() != Some(&root)
        {
            continue;
        }
        if held(&project, &r.id)? {
            if found.is_some() {
                return None;
            }
            found = Some(r.id);
        }
    }
    found
}

/// Accept only project installs whose path we can prove, not installs of a
/// package or switches with unknown operands. Never search ancestor projects.
fn install_target(r: &OperationRecord) -> Option<PathBuf> {
    let mut args = r.argv.iter().map(String::as_str);
    let (mut install, mut path, mut id) = (false, None, None);
    while let Some(arg) = args.next() {
        match arg {
            "install" if !install => install = true,
            "--json" | "--offline" => (),
            "--assume-yes" if install => (),
            "--operation-id" if id.is_none() => id = Some(args.next()?),
            "--path" if install && path.is_none() => path = Some(args.next()?),
            _ => return None,
        }
    }
    if !install || id.is_some_and(|id| id != r.id) {
        return None;
    }
    let cwd = Path::new(&r.cwd);
    if cwd.canonicalize().ok()? != cwd {
        return None;
    }
    let path = Path::new(path.unwrap_or("."));
    if path.as_os_str().is_empty() || path.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let target = cwd.join(path);
    let resolved = target.canonicalize().ok()?;
    if target != resolved || !resolved.join("vibe.toml").is_file() {
        return None;
    }
    Some(resolved)
}

/// Existing empty lock files only. A successful try-lock proves nothing is
/// held; closing our independent file releases it immediately.
fn held(project: &Project, id: &str) -> Option<bool> {
    let rel = format!(".vibe/operation-{id}.lock");
    let path = project.root_path().join(&rel);
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Do not follow reparse points or share delete access while probing.
        options.custom_flags(0x0020_0000).share_mode(3);
    }
    let Some(before) = project.read_file_snapshot_bounded(&rel, 0).ok()? else {
        return Some(false);
    };
    let file = options.open(&path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() != 0 {
        return None;
    }
    match file.try_lock() {
        Ok(()) => return Some(false),
        Err(fs::TryLockError::WouldBlock) => (),
        Err(_) => return None,
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let named = fs::symlink_metadata(&path).ok()?;
        if meta.nlink() != 1 || (meta.dev(), meta.ino()) != (named.dev(), named.ino()) {
            return None;
        }
    }
    let after = project.read_file_snapshot_bounded(&rel, 0).ok()??;
    (before.identity == after.identity).then_some(true)
}
