#![deny(unsafe_code)]
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    InvalidInput,
    IneligibleStorage,
    Busy,
    CompanionMismatch,
    OpenOrStat(&'static str, &'static str),
    RetireFailed(&'static str, &'static str),
    CloseFailed(&'static str),
}
use Failure::*;
fn class(e: io::Error) -> &'static str {
    #[cfg(unix)]
    {
        use nix::libc::*;
        match e.raw_os_error() {
            Some(EBUSY) => "EBUSY",
            Some(EPERM) => "EPERM",
            Some(EACCES) => "EACCES",
            Some(ENOENT) => "ENOENT",
            Some(EROFS) => "EROFS",
            Some(EIO) => "EIO",
            Some(ENOSPC) => "ENOSPC",
            Some(EINVAL) => "EINVAL",
            _ => "other",
        }
    }
    #[cfg(not(unix))]
    {
        match e.kind() {
            io::ErrorKind::NotFound => "ENOENT",
            io::ErrorKind::PermissionDenied => "EACCES",
            _ => "other",
        }
    }
}
pub(super) fn companion(p: &Path, suffix: &str) -> PathBuf {
    let mut os = p.as_os_str().to_owned();
    os.push(suffix);
    os.into()
}
fn verify(p: &Path, f: &File) -> Result<(), Failure> {
    let m = fs::symlink_metadata(p).map_err(|e| OpenOrStat("stat", class(e)))?;
    if !m.is_file()
        || p.canonicalize()
            .map_err(|e| OpenOrStat("resolve", class(e)))?
            != p
    {
        return Err(IneligibleStorage);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let d = f.metadata().map_err(|e| OpenOrStat("fstat", class(e)))?;
        if m.nlink() == 1 && (m.dev(), m.ino()) == (d.dev(), d.ino()) {
            return Ok(());
        }
    }
    Err(IneligibleStorage)
}
fn open(p: &Path, write: bool) -> Result<(PathBuf, File), Failure> {
    if p.file_name().is_none() || p.components().any(|c| c == std::path::Component::ParentDir) {
        return Err(InvalidInput);
    }
    let p = std::path::absolute(p).map_err(|_| InvalidInput)?;
    if !fs::symlink_metadata(&p)
        .map_err(|e| OpenOrStat("stat", class(e)))?
        .is_file()
    {
        return Err(IneligibleStorage);
    }
    let f = File::options()
        .read(true)
        .write(write)
        .open(&p)
        .map_err(|e| OpenOrStat("open", class(e)))?;
    verify(&p, &f)?;
    Ok((p, f))
}
pub fn probe(p: &Path) -> Result<(), Failure> {
    let (_, f) = open(p, false)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let s = nix::sys::statfs::fstatfs(&f).map_err(|e| OpenOrStat("statfs", class(e.into())))?;
        #[cfg(target_os = "linux")]
        if matches!(
            s.filesystem_type().0 as u32,
            0xef53 | 0x58465342 | 0x9123683e | 0x2fc12fc1
        ) {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        if matches!(s.filesystem_type_name().to_bytes(), b"apfs" | b"hfs") {
            return Ok(());
        }
    }
    Err(IneligibleStorage)
}
#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
    file: File,
}
impl Lock {
    pub fn acquire(path: &Path) -> Result<Self, Failure> {
        let (path, file) = open(path, true)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use nix::{
                fcntl::{FcntlArg, fcntl},
                libc,
            };
            file.try_lock().map_err(|e| match e {
                std::fs::TryLockError::WouldBlock => Busy,
                std::fs::TryLockError::Error(e) => OpenOrStat("lock", class(e)),
            })?;
            let region = libc::flock {
                l_type: libc::F_WRLCK as _,
                l_whence: libc::SEEK_SET as _,
                l_start: 0x40000000,
                l_len: 512,
                l_pid: 0,
            };
            #[cfg(target_os = "linux")]
            let cmd = FcntlArg::F_OFD_SETLK(&region);
            #[cfg(target_os = "macos")]
            let cmd = FcntlArg::F_SETLK(&region);
            fcntl(&file, cmd).map_err(|e| match e as i32 {
                libc::EAGAIN | libc::EACCES => Busy,
                _ => OpenOrStat("lock", class(e.into())),
            })?;
            Ok(Self { path, file })
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Err(IneligibleStorage)
    }
    pub fn release(self) -> Result<(), Failure> {
        #[cfg(unix)]
        nix::unistd::close(self.file).map_err(|e| CloseFailed(class(e.into())))?;
        Ok(())
    }
    pub fn retire(self, absorbed: u64) -> Result<(), Failure> {
        if absorbed > i64::MAX as u64 {
            return Err(InvalidInput);
        }
        for suffix in ["-journal", "-wal", "-shm"] {
            match fs::symlink_metadata(companion(&self.path, suffix)) {
                Ok(m)
                    if m.is_file()
                        && (suffix == "-shm" || (suffix == "-wal" && m.len() == absorbed)) => {}
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        && (suffix != "-wal" || absorbed == 0) => {}
                _ => return Err(CompanionMismatch),
            }
        }
        verify(&self.path, &self.file)?;
        fs::remove_file(&self.path).map_err(|e| RetireFailed("unlink", class(e)))?;
        File::open(self.path.parent().ok_or(InvalidInput)?)
            .and_then(|d| d.sync_all())
            .map_err(|e| RetireFailed("sync", class(e)))?;
        self.release()
    }
}
