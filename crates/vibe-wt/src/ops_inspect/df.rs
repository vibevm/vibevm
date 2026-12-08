//! Attribute shared file storage to the first worktree that references it.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use std::{fs::Metadata, path::Path};
use walkdir::WalkDir;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod extents;

#[derive(Default)]
pub(super) struct Usage {
    #[cfg(unix)]
    inodes: std::collections::HashSet<(u64, u64)>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    devices: std::collections::HashMap<u64, Ranges>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Default)]
struct Ranges(std::collections::BTreeMap<u64, u64>);

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Ranges {
    // The map contains disjoint half-open physical intervals; return previously seen bytes.
    fn insert(&mut self, start: u64, end: u64) -> u64 {
        let mut lo = start;
        let mut hi = end;
        let mut shared = 0;
        if let Some((&a, &b)) = self.0.range(..start).next_back()
            && b >= start
        {
            shared += b.min(end) - start;
            lo = a;
            hi = hi.max(b);
            self.0.remove(&a);
        }
        while let Some((&a, &b)) = self.0.range(start..=end).next() {
            shared += end.min(b) - a;
            hi = hi.max(b);
            self.0.remove(&a);
        }
        self.0.insert(lo, hi);
        shared
    }
}

impl Usage {
    pub(super) fn measure(&mut self, path: &Path) -> (u64, u64, u64) {
        let mut files = 0;
        let mut apparent = 0u64;
        let mut physical = 0u64;
        for entry in WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || e.file_name() != ".git")
            .flatten()
        {
            if entry.file_type().is_file()
                && let Ok(meta) = entry.metadata()
            {
                files += 1;
                apparent = apparent.saturating_add(meta.len());
                physical = physical.saturating_add(self.allocated(entry.path(), &meta));
            }
        }
        (files, apparent, physical)
    }

    #[cfg(not(unix))]
    fn allocated(&mut self, _: &Path, meta: &Metadata) -> u64 {
        meta.len()
    }

    #[cfg(unix)]
    fn allocated(&mut self, path: &Path, meta: &Metadata) -> u64 {
        use std::os::unix::fs::MetadataExt;
        if !self.inodes.insert((meta.dev(), meta.ino())) {
            return 0;
        }
        let blocks = meta.blocks().saturating_mul(512);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = path;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if meta.len() != 0
            && let Some(map) = extents::read(path, meta)
        {
            let ranges = self.devices.entry(meta.dev()).or_default();
            let shared = map
                .into_iter()
                .map(|(a, b)| ranges.insert(a, b))
                .sum::<u64>();
            return blocks.saturating_sub(shared);
        }
        blocks
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    #[test]
    fn partial_sharing_counts_only_the_intersection() {
        let mut ranges = super::Ranges::default();
        for (start, end, overlap) in [(2, 4, 0), (6, 9, 0), (3, 7, 2), (4, 5, 1), (0, 9, 7)] {
            assert_eq!(ranges.insert(start, end), overlap);
        }
    }
}
