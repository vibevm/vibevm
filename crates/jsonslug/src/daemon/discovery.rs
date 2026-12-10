//! Validate native executable provenance before running a bounded version probe.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::Options;
use std::{
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[cfg(unix)]
fn trusted(p: &Path, _explicit: bool) -> bool {
    use std::os::unix::fs::MetadataExt;
    let uid = crate::platform::user_id();
    let safe_chain = |path: &Path, allow_owned_dir_link: bool| {
        path.ancestors().all(|a| {
            fs::symlink_metadata(a).is_ok_and(|m| {
                if m.is_symlink() {
                    allow_owned_dir_link && a != path && [0, uid].contains(&m.uid())
                } else {
                    crate::platform::safe_unix_mode(&m)
                        && (a != path || m.is_file() && m.mode() & 0o111 != 0)
                }
            })
        })
    };
    if !safe_chain(p, true) {
        return false;
    }
    fs::canonicalize(p).is_ok_and(|real| safe_chain(&real, false))
}
#[cfg(windows)]
fn trusted(p: &Path, explicit: bool) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    p.ancestors().all(|a| {
        fs::symlink_metadata(a)
            .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
    }) && (explicit || crate::platform::private_file(p, false).is_ok())
}
fn usable(p: &Path, explicit: bool) -> bool {
    if !p.is_absolute()
        || p.components().any(|c| matches!(c, Component::ParentDir))
        || !trusted(p, explicit)
    {
        return false;
    }
    let mut h = [0; 4];
    if File::open(p)
        .and_then(|mut f| f.read_exact(&mut h))
        .is_err()
    {
        return false;
    }
    let native = if cfg!(windows) {
        &h[..2] == b"MZ"
    } else if cfg!(target_os = "macos") {
        matches!(
            u32::from_be_bytes(h),
            0xcafebabe | 0xcafebabf | 0xcffaedfe | 0xfeedfacf
        )
    } else {
        &h == b"\x7fELF"
    };
    if !native {
        return false;
    }
    let Ok(mut child) = Command::new(p)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut b = Vec::new();
                return status.success()
                    && child
                        .stdout
                        .take()
                        .is_some_and(|s| s.take(128).read_to_end(&mut b).is_ok())
                    && b == concat!("jsonslug ", env!("CARGO_PKG_VERSION"), "\n").as_bytes();
            }
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}
pub(super) fn find(o: &Options) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "jsonslug.exe"
    } else {
        "jsonslug"
    };
    std::iter::once((o.current_exe.with_file_name(name), true))
        .chain(o.pinned.iter().cloned().map(|p| (p, true)))
        .chain(
            o.search_path
                .iter()
                .filter(|d| d.is_absolute())
                .map(|d| (d.join(name), false)),
        )
        .find(|(p, explicit)| usable(p, *explicit))
        .map(|(p, _)| p)
}
