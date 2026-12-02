//! The path-length budget of fresh dependency slots.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#TREE-VIBEDEPS");

use std::path::Path;

use super::ResolvedDep;
use crate::{WorkspaceError, vibedeps::slot_abs_path};

/// MAX_PATH leaves 259 usable UTF-16 units. tempfile's Windows persist
/// (MoveFileExW / SetFileAttributesW on the path without the `\\?\` prefix)
/// runs on a staging file beside each payload, named `.vibe-place-` plus 6
/// random characters (18 units; vibedeps/slot_diff.rs fn staged_file). The
/// 19-unit `.vibe-record-` name at the slot root is the longest staging name,
/// so 259 - 19 = 240 is a conservative bound on a payload destination.
const WINDOWS_SLOT_PATH_LIMIT: usize = 240;

#[cfg(test)]
thread_local! {
    static TEST_LIMIT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(super) fn set_test_limit(limit: Option<usize>) {
    TEST_LIMIT.with(|cell| cell.set(limit));
}

pub(super) fn host_limit() -> Option<usize> {
    #[cfg(test)]
    if let Some(limit) = TEST_LIMIT.with(|cell| cell.get()) {
        return Some(limit);
    }
    if cfg!(windows) {
        Some(WINDOWS_SLOT_PATH_LIMIT)
    } else {
        None
    }
}

pub(super) fn check_fresh_slots(
    workspace_root: &Path,
    resolution: &[ResolvedDep],
    limit: Option<usize>,
) -> Result<(), WorkspaceError> {
    let Some(limit) = limit else { return Ok(()) };
    let mut longest = None;
    for dep in resolution {
        if super::is_in_place(dep)
            || crate::vibedeps::is_materialised(workspace_root, &dep.group, &dep.name, &dep.version)
            || !dep.content_dir.is_dir()
        {
            continue;
        }
        let slot = slot_abs_path(workspace_root, &dep.group, &dep.name, &dep.version);
        measure(&dep.content_dir, &slot, &mut longest)?;
    }
    if let Some((path, length)) = longest
        && length > limit
    {
        return Err(WorkspaceError::PathTooLong {
            path,
            length,
            limit,
        });
    }
    Ok(())
}

fn measure(
    source: &Path,
    destination: &Path,
    longest: &mut Option<(std::path::PathBuf, usize)>,
) -> Result<(), WorkspaceError> {
    let mut entries = std::fs::read_dir(source)
        .and_then(|entries| entries.collect::<std::io::Result<Vec<_>>>())
        .map_err(|e| super::io_err(source, e))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let kind = entry
            .file_type()
            .map_err(|e| super::io_err(&entry.path(), e))?;
        let dest = destination.join(name);
        if kind.is_dir() {
            measure(&entry.path(), &dest, longest)?;
        } else if kind.is_file() {
            let units = dest.as_os_str().to_string_lossy().encode_utf16().count()
                + usize::from(dest.extension().is_some_and(|ext| ext == "md"));
            if longest.as_ref().is_none_or(|(_, length)| units > *length) {
                *longest = Some((dest, units));
            }
        }
    }
    Ok(())
}
