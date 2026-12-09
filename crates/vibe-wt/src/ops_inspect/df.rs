//! Attribute shared file storage to the first worktree that references it.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use std::{fs::Metadata, path::Path};
use walkdir::WalkDir;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod extents;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::identity as file_identity;

#[derive(Default)]
pub(super) struct Usage {
    #[cfg(unix)]
    inodes: std::collections::HashSet<(u64, u64)>,
    #[cfg(windows)]
    inodes: std::collections::HashSet<(u64, [u8; 16])>,
    #[cfg(windows)]
    clusters: vibe_reflink::CapabilityCache,
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    devices: std::collections::HashMap<u64, Ranges>,
    #[cfg(target_os = "linux")]
    encoded: std::collections::HashSet<(u64, u64, u64)>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Clone, Copy)]
enum ExtentSpan {
    Physical(u64, u64),
    #[cfg(target_os = "linux")]
    Encoded {
        physical: u64,
        length: u64,
    },
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[derive(Default)]
struct Ranges(std::collections::BTreeMap<u64, u64>);

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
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
            .follow_root_links(false)
            .into_iter()
            .filter_entry(|e| {
                #[cfg(windows)]
                if e.file_type().is_dir() {
                    if !e
                        .metadata()
                        .is_ok_and(|m| !vibe_reflink::is_symlink_or_junction(&m))
                    {
                        return false;
                    }
                }
                e.depth() == 0 || e.file_name() != ".git"
            })
            .flatten()
        {
            if entry.file_type().is_file()
                && let Ok(meta) = entry.metadata()
                && !vibe_reflink::is_symlink_or_junction(&meta)
            {
                files += 1;
                apparent = apparent.saturating_add(meta.len());
                physical = physical.saturating_add(self.allocated(entry.path(), &meta));
            }
        }
        (files, apparent, physical)
    }

    #[cfg(not(any(unix, windows)))]
    fn allocated(&mut self, _: &Path, meta: &Metadata) -> u64 {
        meta.len()
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn shared(&mut self, dev: u64, spans: impl IntoIterator<Item = ExtentSpan>) -> u64 {
        let ranges = self.devices.entry(dev).or_default();
        spans
            .into_iter()
            .map(|span| match span {
                ExtentSpan::Physical(a, b) => ranges.insert(a, b),
                // Encoded lengths are logical; they cannot be added to a disk address.
                #[cfg(target_os = "linux")]
                ExtentSpan::Encoded { physical, length } => {
                    if self.encoded.insert((dev, physical, length)) {
                        0
                    } else {
                        length
                    }
                }
            })
            .fold(0, u64::saturating_add)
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
            let shared = self.shared(meta.dev(), map);
            return blocks.saturating_sub(shared);
        }
        blocks
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn adjacent_encoded_extents_share_only_across_clones() {
        let spans = [3341, 3342].map(|block| super::ExtentSpan::Encoded {
            physical: block * 4096,
            length: 128 * 1024,
        });
        let mut usage = super::Usage::default();
        assert_eq!(usage.shared(1, spans), 0);
        assert_eq!(usage.shared(1, spans), 256 * 1024);
        assert_eq!(usage.shared(2, spans), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn physical_and_encoded_addresses_are_accounted_separately() {
        use super::ExtentSpan::*;
        let encoded = Encoded {
            physical: 4096,
            length: 8192,
        };
        let mut usage = super::Usage::default();
        assert_eq!(usage.shared(1, [Physical(4096, 8192), encoded]), 0);
        assert_eq!(
            usage.shared(1, [Physical(6144, 10240), encoded]),
            2048 + 8192
        );
    }

    #[test]
    fn partial_sharing_counts_only_the_intersection() {
        let mut ranges = super::Ranges::default();
        for (start, end, overlap) in [(2, 4, 0), (6, 9, 0), (3, 7, 2), (4, 5, 1), (0, 9, 7)] {
            assert_eq!(ranges.insert(start, end), overlap);
        }
    }
}
