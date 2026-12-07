use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
#[derive(Serialize, Deserialize, Default, Clone)]
pub(super) struct Usage {
    pub(super) logical_bytes: u64,
    allocated_bytes: Option<u64>,
    reclaimable_bytes: Option<u64>,
    pub(super) partial: bool,
}
// Partial totals are observations, never reclaim estimates. One serial walker serves all volumes.
pub(super) fn walk(root: &Path, stop: &AtomicBool) -> Option<Usage> {
    let start = Instant::now();
    let mut result = Usage {
        allocated_bytes: cfg!(unix).then_some(0),
        ..Default::default()
    };
    let meta = std::fs::symlink_metadata(root).ok()?;
    if !meta.is_dir() || reparse(&meta) {
        return None;
    }
    let mut iter = walkdir::WalkDir::new(root)
        .max_open(8)
        .follow_root_links(false)
        .follow_links(false)
        .same_file_system(true)
        .into_iter();
    let mut count = 0;
    while let Some(entry) = iter.next() {
        count += 1;
        if count > 100_000
            || start.elapsed() > Duration::from_secs(2)
            || stop.load(Ordering::Relaxed)
        {
            result.partial = true;
            break;
        }
        let Ok(entry) = entry else {
            result.partial = true;
            continue;
        };
        if entry.file_name() == ".git" && entry.depth() > 0 {
            if entry.file_type().is_dir() {
                iter.skip_current_dir();
            }
            continue;
        }
        let Ok(m) = entry.metadata() else {
            result.partial = true;
            continue;
        };
        if reparse(&m) || entry.depth() >= 64 {
            if m.is_dir() {
                iter.skip_current_dir();
                result.partial = true;
            }
            continue;
        }
        if m.is_file() {
            result.logical_bytes = result.logical_bytes.saturating_add(m.len());
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                result.allocated_bytes = result
                    .allocated_bytes
                    .map(|n| n.saturating_add(m.blocks().saturating_mul(512)));
            }
        }
    }
    Some(result)
}
fn reparse(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
