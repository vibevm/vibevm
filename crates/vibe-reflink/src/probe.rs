//! Read-only filesystem identification and a disposable, strict clone test.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use crate::{CapabilityCache, LinkError, LinkMode, LinkOptions, link_file};
use std::{io, path::Path};

/// Name of the filesystem containing an existing path, independent of CoW capability.
/// ```
/// let dir = tempfile::tempdir()?;
/// assert!(!vibe_reflink::filesystem_name(dir.path())?.is_empty());
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn filesystem_name(path: &Path) -> io::Result<String> {
    name(path)
}

#[cfg(target_os = "linux")]
fn name(path: &Path) -> io::Result<String> {
    // Linux UAPI magic numbers are 32-bit, including on signed-long ABIs.
    let magic = rustix::fs::statfs(path)?.f_type as u32;
    Ok(match magic {
        0x58465342 => "xfs",
        0x9123683e => "btrfs",
        0xef53 => "ext4", // shared by ext2/3/4
        0x2fc12fc1 => "zfs",
        0xca451a4e => "bcachefs",
        0x01021994 => "tmpfs",
        0x794c7630 => "overlayfs",
        0x6969 => "nfs",
        0x65735546 => "fuse",
        0xfe534d42 => "smb2",
        other => return Ok(format!("unknown(0x{other:x})")),
    }
    .to_owned())
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "Darwin statfs provides the filesystem type name"
)]
fn name(path: &Path) -> io::Result<String> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = MaybeUninit::uninit();
    // SAFETY: path is a live C string; stat points to a writable statfs struct.
    if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful statfs initialized the structure, including f_fstypename.
    let bytes: Vec<_> = unsafe { stat.assume_init() }
        .f_fstypename
        .into_iter()
        .take_while(|&b| b != 0)
        .map(|b| b as u8)
        .collect();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(windows)]
#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "Win32 volume information returns the filesystem name"
)]
fn name(path: &Path) -> io::Result<String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
    let root = crate::platform::volume_root(&path.canonicalize()?)?;
    let mut buf = [0u16; 261];
    // SAFETY: root is NUL-terminated, buf is writable for the supplied length,
    // and all unrequested outputs are optional null pointers.
    if unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(String::from_utf16_lossy(
        &buf[..buf.iter().position(|&b| b == 0).unwrap_or(buf.len())],
    ))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn name(_: &Path) -> io::Result<String> {
    Ok("unknown".to_owned())
}

/// Try cloning one populated file in a private temporary directory on this volume.
/// I/O failures are distinct from a filesystem rejecting reflinks.
/// ```
/// let dir = tempfile::tempdir()?;
/// let supported = vibe_reflink::probe_reflink_support(dir.path())?;
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn probe_reflink_support(dir: &Path) -> io::Result<bool> {
    // Exclusive creation and TempDir ownership cover both paths on all exits.
    let prefix = format!(".vwt-probe-{}-", std::process::id());
    let mut builder = tempfile::Builder::new();
    builder.prefix(&prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let scratch = builder.tempdir_in(dir)?;
    let src = scratch.path().join("source");
    use io::Write;
    {
        let mut file = std::fs::File::create_new(&src)?;
        file.write_all(&[0x5a; 4096])?;
        // OpenZFS may reject cloning dirty blocks even when the pool supports CoW.
        file.sync_data()?;
    }
    match link_file(
        &src,
        &scratch.path().join("clone"),
        LinkOptions::with_link_mode(LinkMode::Reflink),
        &CapabilityCache::new(),
    ) {
        Ok(stats) => Ok(stats.reflinked_files == 1),
        Err(LinkError::ReflinkUnsupported { .. }) => Ok(false),
        Err(LinkError::Io { source, .. }) => Err(source),
        Err(err) => Err(io::Error::other(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn strict_clone_does_not_count_a_byte_copy_on_tmpfs() {
        let Ok(dir) = tempfile::tempdir_in("/dev/shm") else {
            return;
        };
        if filesystem_name(dir.path()).unwrap() != "tmpfs" {
            return;
        }
        let src = dir.path().join("src");
        let dst = dir.path().join("dst");
        std::fs::write(&src, [0x5a; 4096]).unwrap();
        let result = link_file(
            &src,
            &dst,
            LinkOptions::with_link_mode(LinkMode::Reflink),
            &CapabilityCache::new(),
        );
        assert!(matches!(result, Err(LinkError::ReflinkUnsupported { .. })));
        assert!(!dst.exists());
        assert!(!probe_reflink_support(dir.path()).unwrap());
    }

    #[test]
    fn live_probe_preserves_directory_and_distinguishes_io_errors() {
        let dir = tempfile::tempdir().unwrap();
        let sentinel = dir.path().join("source");
        std::fs::write(&sentinel, b"existing").unwrap();
        assert!(!filesystem_name(dir.path()).unwrap().is_empty());
        assert!(probe_reflink_support(dir.path()).is_ok());
        assert!(probe_reflink_support(&sentinel).is_err());
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"existing");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
