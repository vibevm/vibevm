//! Bounded, read-only extent enumeration. Never publish a partial map on failure.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use std::{
    fs::{File, Metadata, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

const MAX_EXTENTS: usize = 4096;
use super::ExtentSpan;
type Map = Vec<ExtentSpan>;

pub(super) fn read(path: &Path, snapshot: &Metadata) -> Option<Map> {
    // A replacement symlink or FIFO must not make df follow a link or hang.
    let fd = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = fd.metadata().ok()?;
    if !meta.is_file() || meta.dev() != snapshot.dev() || meta.ino() != snapshot.ino() {
        return None;
    }
    query(&fd, meta.len())
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Extent {
    logical: u64,
    physical: u64,
    length: u64,
    reserved: [u64; 2],
    flags: u32,
    padding: [u32; 3],
}
#[cfg(target_os = "linux")]
#[repr(C)]
struct Page {
    start: u64,
    length: u64,
    flags: u32,
    mapped: u32,
    count: u32,
    reserved: u32,
    extents: [Extent; 64],
}
#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "Read one bounded FIEMAP response into an owned C-layout buffer."
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "FIEMAP is a read-only extent query; count is bounded by the backing array."
)]
fn page(fd: &File, page: &mut Page) -> bool {
    // SAFETY: Linux fiemap header is 32 bytes, immediately followed by count 56-byte extents.
    const {
        assert!(std::mem::offset_of!(Page, extents) == 32 && size_of::<Extent>() == 56);
    }
    unsafe { libc::ioctl(fd.as_raw_fd(), 0xC020660Bu32 as _, std::ptr::from_mut(page)) == 0 }
}
#[cfg(target_os = "linux")]
fn query(fd: &File, _: u64) -> Option<Map> {
    const LAST: u32 = 1;
    const ENCODED: u32 = 0x8;
    const SHARED: u32 = 0x2000;
    const UNWRITTEN: u32 = 0x800;
    let mut result = Vec::new();
    let mut start = 0;
    for batch in 0..MAX_EXTENTS / 64 {
        let mut p = Page {
            start,
            length: u64::MAX - start,
            flags: u32::from(batch == 0),
            mapped: 0,
            count: 64,
            reserved: 0,
            extents: [Extent::default(); 64],
        };
        if !page(fd, &mut p) {
            return None;
        }
        let extents = p.extents.get(..p.mapped as usize)?;
        for e in extents {
            // Unknown/delalloc, inline, or future layouts: use st_blocks.
            if e.flags & !(LAST | SHARED | UNWRITTEN | ENCODED) != 0
                || e.length == 0
                || e.logical < start
            {
                return None;
            }
            start = e.logical.checked_add(e.length)?;
            if e.physical == 0 {
                return None;
            }
            result.push(if e.flags & ENCODED != 0 {
                ExtentSpan::Encoded {
                    physical: e.physical,
                    length: e.length,
                }
            } else {
                ExtentSpan::Physical(e.physical, e.physical.checked_add(e.length)?)
            });
        }
        if extents.is_empty() || extents.last()?.flags & LAST != 0 {
            return Some(result);
        }
    }
    None
}

#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "Read a single log2phys record from an open regular file."
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "F_LOG2PHYS_EXT uses an initialized platform log2phys structure for both input and output."
)]
fn extent(fd: &File, offset: u64, remaining: u64) -> Option<(u64, u64)> {
    let mut data = libc::log2phys {
        l2p_flags: 0,
        l2p_contigbytes: remaining.try_into().ok()?,
        l2p_devoffset: offset.try_into().ok()?,
    };
    // SAFETY: the kernel reads and fills exactly one libc log2phys; the fd lives through this call.
    if unsafe {
        libc::fcntl(
            fd.as_raw_fd(),
            libc::F_LOG2PHYS_EXT,
            std::ptr::from_mut(&mut data),
        )
    } != 0
    {
        return None;
    }
    Some((
        data.l2p_devoffset.try_into().ok()?,
        data.l2p_contigbytes.try_into().ok()?,
    ))
}
#[cfg(target_os = "macos")]
fn query(fd: &File, len: u64) -> Option<Map> {
    let mut result = Vec::new();
    let mut offset = 0;
    while offset < len && result.len() < MAX_EXTENTS {
        let (addr, size) = extent(fd, offset, len - offset)?;
        if size == 0 {
            return None;
        }
        result.push(ExtentSpan::Physical(addr, addr.checked_add(size)?));
        offset = offset.checked_add(size)?;
    }
    (offset >= len).then_some(result)
}
