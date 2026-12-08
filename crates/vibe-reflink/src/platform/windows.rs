//! Windows ReFS CoW block cloning (`FSCTL_DUPLICATE_EXTENTS_TO_FILE`) and
//! unprivileged NTFS directory junctions (`FSCTL_SET_REPARSE_POINT`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::ffi::{OsStr, c_void};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_SPARSE_FILE, GetDiskFreeSpaceW, GetVolumeInformationByHandleW,
    GetVolumePathNameW,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    DUPLICATE_EXTENTS_DATA, FILE_SET_SPARSE_BUFFER, FSCTL_DUPLICATE_EXTENTS_TO_FILE,
    FSCTL_SET_REPARSE_POINT, FSCTL_SET_SPARSE,
};

use super::{CloneOutcome, apply_file_metadata};

/// Volume flag indicating ReFS block refcounting support (`0x0800_0000`).
const FILE_SUPPORTS_BLOCK_REFCOUNTING: u32 = 0x0800_0000;
/// `IO_REPARSE_TAG_MOUNT_POINT` for NTFS directory junctions.
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
/// `REPARSE_DATA_BUFFER` header up to and including `Reserved`.
const REPARSE_HEADER_BYTES: usize = 8;
/// Four `u16` offset/length fields in `MountPointReparseBuffer`.
const MOUNT_POINT_FIELDS_BYTES: usize = 8;
/// `MAXIMUM_REPARSE_DATA_BUFFER_SIZE`.
const MAX_REPARSE_BUFFER_BYTES: usize = 16 * 1024;
/// Maximum byte count per `FSCTL_DUPLICATE_EXTENTS_TO_FILE` call (1 GiB, < 4 GiB ReFS limit).
const MAX_DUPLICATE_CHUNK_BYTES: u64 = 1 << 30;

/// Attempt a Windows ReFS / Dev Drive CoW clone using `FSCTL_DUPLICATE_EXTENTS_TO_FILE`.
pub(crate) fn reflink_file(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    preserve_mtime: bool,
    cache: &crate::CapabilityCache,
    volume: crate::VolumeId,
    verified: bool,
) -> CloneOutcome {
    let src_file = match File::open(src) {
        Ok(file) => file,
        Err(err) => return CloneOutcome::Error(err),
    };

    if !verified {
        match volume_supports_block_refcounting(&src_file) {
            Ok(true) => {}
            Ok(false) => {
                return CloneOutcome::Unsupported(
                    "source volume does not advertise FILE_SUPPORTS_BLOCK_REFCOUNTING".to_owned(),
                );
            }
            Err(err) => return CloneOutcome::Unsupported(err.to_string()),
        }
    }

    let dst_file = match OpenOptions::new().write(true).create_new(true).open(dst) {
        Ok(file) => file,
        Err(err) => return CloneOutcome::Error(err),
    };

    if !verified {
        match volume_supports_block_refcounting(&dst_file) {
            Ok(true) => {}
            Ok(false) => {
                drop(dst_file);
                let _ = fs::remove_file(dst);
                return CloneOutcome::Unsupported(
                    "destination volume does not advertise FILE_SUPPORTS_BLOCK_REFCOUNTING"
                        .to_owned(),
                );
            }
            Err(err) => {
                drop(dst_file);
                let _ = fs::remove_file(dst);
                return CloneOutcome::Unsupported(err.to_string());
            }
        }
    }

    let clone = || -> io::Result<()> {
        let sparse = src_meta.file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE != 0;
        if src_meta.len() != 0 || sparse {
            // Growing a non-sparse ReFS file reserves clusters even when the clone succeeds.
            set_sparse(&dst_file, true)?;
        }
        if src_meta.len() != 0 {
            let cluster = cache.cluster_size(volume, dst)?;
            clone_extents_chunked(&src_file, &dst_file, src_meta.len(), cluster)?;
            if !sparse {
                set_sparse(&dst_file, false)?;
            }
        }
        Ok(())
    };
    if let Err(err) = clone() {
        drop(dst_file);
        let _ = fs::remove_file(dst);
        if is_fallback_win32_error(err.raw_os_error()) {
            return CloneOutcome::Unsupported(err.to_string());
        }
        return CloneOutcome::Error(err);
    }

    if let Err(err) = apply_file_metadata(&dst_file, src_meta, preserve_mtime) {
        drop(dst_file);
        let _ = fs::remove_file(dst);
        return CloneOutcome::Error(err);
    }

    CloneOutcome::Cloned
}

fn clone_extents_chunked(
    src_file: &File,
    dst_file: &File,
    file_size: u64,
    cluster_size: u64,
) -> io::Result<()> {
    dst_file.set_len(file_size)?;
    let total_aligned = file_size
        .div_ceil(cluster_size)
        .saturating_mul(cluster_size);
    let max_chunk = (MAX_DUPLICATE_CHUNK_BYTES / cluster_size).max(1) * cluster_size;

    let mut offset = 0u64;
    while offset < total_aligned {
        let remaining = total_aligned - offset;
        let chunk = remaining.min(max_chunk);
        let data = DUPLICATE_EXTENTS_DATA {
            FileHandle: src_file.as_raw_handle() as HANDLE,
            SourceFileOffset: i64::try_from(offset)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "offset overflow"))?,
            TargetFileOffset: i64::try_from(offset)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "offset overflow"))?,
            ByteCount: i64::try_from(chunk)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "chunk overflow"))?,
        };
        duplicate_extents_ioctl(dst_file, &data)?;
        offset = offset.saturating_add(chunk);
    }
    Ok(())
}

/// Create an unprivileged NTFS directory junction at `link` pointing to `target`.
pub(crate) fn create_junction(link: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir(link)?;
    match write_reparse_point(link, target) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_dir(link);
            Err(err)
        }
    }
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "GetVolumeInformationByHandleW FFI query for ReFS FILE_SUPPORTS_BLOCK_REFCOUNTING"
)]
fn volume_supports_block_refcounting(file: &File) -> io::Result<bool> {
    let mut fs_flags = 0u32;
    // SAFETY: `file` owns a live OS handle and `fs_flags` is a valid out-pointer;
    // all optional output buffer pointers are NULL with 0 length.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            file.as_raw_handle() as HANDLE,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut fs_flags,
            std::ptr::null_mut(),
            0,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((fs_flags & FILE_SUPPORTS_BLOCK_REFCOUNTING) != 0)
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "GetVolumePathNameW FFI query for the volume mount point"
)]
pub(crate) fn volume_root(path: &Path) -> io::Result<Vec<u16>> {
    let wide_path: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut volume_buf = vec![0u16; (wide_path.len() + 1).max(261)];
    // SAFETY: `wide_path` is NUL-terminated and `volume_buf` has `volume_buf.len()` writable u16s.
    let ok = unsafe {
        GetVolumePathNameW(
            wide_path.as_ptr(),
            volume_buf.as_mut_ptr(),
            u32::try_from(volume_buf.len()).unwrap_or(u32::MAX),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(volume_buf)
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "GetVolumePathNameW and GetDiskFreeSpaceW FFI query for ReFS cluster alignment"
)]
pub(crate) fn volume_cluster_size(path: &Path) -> io::Result<u64> {
    let volume_buf = volume_root(path)?;
    let mut sectors_per_cluster = 0u32;
    let mut bytes_per_sector = 0u32;
    let mut free_clusters = 0u32;
    let mut total_clusters = 0u32;
    // SAFETY: `volume_buf` is NUL-terminated by `GetVolumePathNameW` and all four
    // out-pointers reference live stack `u32` variables.
    let ok = unsafe {
        GetDiskFreeSpaceW(
            volume_buf.as_ptr(),
            &mut sectors_per_cluster,
            &mut bytes_per_sector,
            &mut free_clusters,
            &mut total_clusters,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let size = u64::from(sectors_per_cluster) * u64::from(bytes_per_sector);
    if size == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "zero volume cluster size",
        ));
    }
    Ok(size)
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "FSCTL_SET_SPARSE avoids reserving backing clusters before ReFS block cloning."
)]
fn set_sparse(file: &File, sparse: bool) -> io::Result<()> {
    let input = FILE_SET_SPARSE_BUFFER { SetSparse: sparse };
    let mut returned = 0;
    // SAFETY: the writable handle, initialized input and byte count live through the synchronous call.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            std::ptr::from_ref(&input).cast(),
            size_of::<FILE_SET_SPARSE_BUFFER>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "DeviceIoControl FSCTL_DUPLICATE_EXTENTS_TO_FILE FFI syscall for ReFS CoW cloning"
)]
fn duplicate_extents_ioctl(dst_file: &File, data: &DUPLICATE_EXTENTS_DATA) -> io::Result<()> {
    let mut returned = 0u32;
    // SAFETY: `dst_file` owns a live writable handle, `data` points to an initialized
    // `DUPLICATE_EXTENTS_DATA` struct live across the synchronous ioctl, and `returned`
    // is a live stack `u32`.
    let ok = unsafe {
        DeviceIoControl(
            dst_file.as_raw_handle() as HANDLE,
            FSCTL_DUPLICATE_EXTENTS_TO_FILE,
            (data as *const DUPLICATE_EXTENTS_DATA).cast::<c_void>(),
            u32::try_from(std::mem::size_of::<DUPLICATE_EXTENTS_DATA>()).unwrap_or(0),
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "DeviceIoControl FSCTL_SET_REPARSE_POINT FFI syscall for unprivileged NTFS directory junctions"
)]
fn write_reparse_point(path: &Path, target: &Path) -> io::Result<()> {
    let clean_target = strip_verbatim_prefix(target);
    let substitute: Vec<u16> = OsStr::new(&format!(r"\??\{clean_target}"))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let print: Vec<u16> = OsStr::new(&clean_target)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let substitute_bytes = (substitute.len() - 1) * 2;
    let print_bytes = (print.len() - 1) * 2;
    let path_buffer = (substitute.len() + print.len()) * 2;
    let data_length = MOUNT_POINT_FIELDS_BYTES + path_buffer;
    if REPARSE_HEADER_BYTES + data_length > MAX_REPARSE_BUFFER_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "junction target `{}` exceeds maximum reparse buffer size",
                target.display()
            ),
        ));
    }

    let mut buffer = Vec::with_capacity(REPARSE_HEADER_BYTES + data_length);
    buffer.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buffer.extend_from_slice(&(data_length as u16).to_le_bytes());
    buffer.extend_from_slice(&0u16.to_le_bytes());
    buffer.extend_from_slice(&0u16.to_le_bytes());
    buffer.extend_from_slice(&(substitute_bytes as u16).to_le_bytes());
    buffer.extend_from_slice(&((substitute_bytes + 2) as u16).to_le_bytes());
    buffer.extend_from_slice(&(print_bytes as u16).to_le_bytes());
    for unit in substitute.iter().chain(print.iter()) {
        buffer.extend_from_slice(&unit.to_le_bytes());
    }

    let handle = open_reparse_handle(path)?;
    let mut returned = 0u32;
    // SAFETY: `handle` owns a live directory handle opened with backup/reparse flags,
    // `buffer` is a valid `REPARSE_DATA_BUFFER` whose length matches `buffer.len()`,
    // and `returned` is a live `u32`.
    let ok = unsafe {
        DeviceIoControl(
            handle.as_raw_handle() as HANDLE,
            FSCTL_SET_REPARSE_POINT,
            buffer.as_ptr().cast::<c_void>(),
            u32::try_from(buffer.len()).unwrap_or(0),
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn open_reparse_handle(path: &Path) -> io::Result<File> {
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

fn strip_verbatim_prefix(path: &Path) -> String {
    let text = path.to_string_lossy();
    for prefix in [r"\\?\", r"\??\"] {
        if let Some(rest) = text.strip_prefix(prefix)
            && !rest.starts_with("UNC\\")
        {
            return rest.to_owned();
        }
    }
    text.into_owned()
}

fn is_fallback_win32_error(code: Option<i32>) -> bool {
    // 1 = ERROR_INVALID_FUNCTION, 17 = ERROR_NOT_SAME_DEVICE,
    // 50 = ERROR_NOT_SUPPORTED, 87 = ERROR_INVALID_PARAMETER.
    matches!(code, Some(1 | 17 | 50 | 87))
}
