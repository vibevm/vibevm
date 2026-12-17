//! Windows file identities and bounded physical allocation maps.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::Usage;
use std::{
    fs::{File, Metadata, OpenOptions},
    mem::offset_of,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows_sys::Win32::{
    Foundation::{ERROR_MORE_DATA, GetLastError},
    Storage::FileSystem::{
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FileIdInfo, GetFileInformationByHandleEx,
    },
    System::{
        IO::DeviceIoControl,
        Ioctl::{
            FSCTL_GET_RETRIEVAL_POINTERS, RETRIEVAL_POINTERS_BUFFER,
            RETRIEVAL_POINTERS_BUFFER_0 as Extent,
        },
    },
};

fn open_regular_file(path: &Path) -> Option<(File, Metadata)> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || vibe_reflink::is_symlink_or_junction(&meta) {
        return None;
    }
    Some((file, meta))
}

pub(crate) fn path_identity(path: &Path) -> Option<(u64, [u8; 16])> {
    let (file, _) = open_regular_file(path)?;
    identity(&file)
}

impl Usage {
    pub(super) fn allocated(&mut self, path: &Path, meta: &Metadata) -> u64 {
        self.query_file(path).unwrap_or(meta.len())
    }

    fn query_file(&mut self, path: &Path) -> Option<u64> {
        let (file, meta) = open_regular_file(path)?;
        let (dev, id) = identity(&file)?;
        if !self.inodes.insert((dev, id)) || meta.len() == 0 {
            return Some(0);
        }
        let cluster = self
            .clusters
            .cluster_size(vibe_reflink::VolumeId::from_raw(dev), path)
            .ok()?;
        let map = allocated_extents(&file, cluster)?;
        let ranges = self.devices.entry(dev).or_default();
        Some(
            map.into_iter()
                .map(|(a, b)| b - a - ranges.insert(a, b))
                .sum(),
        )
    }
}

#[allow(unsafe_code, reason = "Read the full file ID from a live file handle.")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "ReFS identities require FileIdInfo; the legacy 64-bit index can collide."
)]
pub(crate) fn identity(file: &File) -> Option<(u64, [u8; 16])> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: FileIdInfo writes one FILE_ID_INFO, and the handle and buffer live through the call.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    // A filesystem without 128-bit IDs may return the all-zero sentinel.
    (ok != 0 && info.FileId.Identifier != [0; 16])
        .then_some((info.VolumeSerialNumber, info.FileId.Identifier))
}

const PAGE_EXTENTS: usize = 64;
const MAX_EXTENTS: usize = 4096;
#[repr(C)]
struct Page {
    count: u32,
    start: i64,
    extents: [Extent; PAGE_EXTENTS],
}
const _: () = {
    assert!(offset_of!(Page, start) == 8 && offset_of!(Page, extents) == 16);
    assert!(offset_of!(Page, extents) == offset_of!(RETRIEVAL_POINTERS_BUFFER, Extents));
    assert!(size_of::<Extent>() == 16 && offset_of!(Extent, Lcn) == 8);
};

#[allow(unsafe_code, reason = "Query one bounded page of retrieval pointers.")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Read-only Win32 ioctl; the returned byte count and extent count are validated before use."
)]
fn read_page(file: &File, start: i64, page: &mut Page) -> Option<bool> {
    let mut bytes = 0;
    // SAFETY: synchronous handle; input and output are disjoint, live, correctly sized C-layout buffers.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_GET_RETRIEVAL_POINTERS,
            std::ptr::from_ref(&start).cast(),
            size_of::<i64>() as u32,
            std::ptr::from_mut(page).cast(),
            size_of::<Page>() as u32,
            &mut bytes,
            std::ptr::null_mut(),
        )
    };
    // SAFETY: reading this thread's last error immediately after DeviceIoControl failed.
    if ok == 0 && unsafe { GetLastError() } != ERROR_MORE_DATA {
        return None;
    }
    let count = page.count as usize;
    if count == 0
        || count > PAGE_EXTENTS
        || (bytes as usize) < offset_of!(Page, extents) + count * size_of::<Extent>()
    {
        return None;
    }
    Some(ok != 0)
}

fn allocated_extents(file: &File, cluster: u64) -> Option<Vec<(u64, u64)>> {
    let mut result = Vec::new();
    let mut vcn = 0;
    let mut seen = 0;
    while seen < MAX_EXTENTS {
        let mut page = Page {
            count: 0,
            start: 0,
            extents: [Extent::default(); PAGE_EXTENTS],
        };
        let complete = read_page(file, vcn, &mut page)?;
        seen += page.count as usize;
        if seen > MAX_EXTENTS || page.start != vcn {
            return None;
        }
        for extent in &page.extents[..page.count as usize] {
            if extent.NextVcn <= vcn {
                return None;
            }
            if extent.Lcn != -1 {
                let lcn = u64::try_from(extent.Lcn).ok()?;
                let end = lcn.checked_add((extent.NextVcn - vcn) as u64)?;
                result.push((lcn.checked_mul(cluster)?, end.checked_mul(cluster)?));
            }
            vcn = extent.NextVcn;
        }
        if complete {
            return Some(result);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn path_identity_matches_hardlinks_and_rejects_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        let alias = dir.path().join("alias");
        assert_eq!(super::path_identity(&file), None);
        std::fs::write(&file, b"small").unwrap();
        let id = super::path_identity(&file).unwrap();
        std::fs::hard_link(&file, &alias).unwrap();
        assert_eq!(super::path_identity(&alias), Some(id));
    }

    #[test]
    fn resident_hardlinks_are_counted_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, b"small").unwrap();
        std::fs::hard_link(&file, dir.path().join("alias")).unwrap();
        let mut usage = super::Usage::default();
        let first = usage.measure(&file).2;
        assert!(first >= 5);
        assert_eq!(usage.measure(&dir.path().join("alias")), (1, 5, 0));
    }
}
