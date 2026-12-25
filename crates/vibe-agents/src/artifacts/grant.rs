#![deny(unsafe_code)]
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{File, Metadata, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
pub(super) const BLOCK: usize = 65536;
pub(super) const LIMIT: usize = 10 * 1024 * 1024;
pub(super) const TEXT: usize = 512 * 1024;
const TTL: Duration = Duration::from_secs(600);
pub type Id = [u8; 32];
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Expired,
    Mismatch,
    Stale,
    Binary,
    TooLarge,
    SharingDisabled,
    Io,
}
impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}
use Error::*;
#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    pub worktree: PathBuf,
    pub client: Option<String>,
    pub ssh: bool,
}
#[derive(Clone, Debug)]
pub struct Info {
    pub path: PathBuf,
    pub directory: bool,
    pub id: Option<Id>,
    pub bytes: u64,
    pub binary: bool,
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Identity {
    size: u64,
    #[cfg(unix)]
    stat: [i128; 7],
    #[cfg(windows)]
    stat: [u64; 3],
}
fn identity(m: &Metadata) -> Identity {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt;
    Identity {
        size: m.len(),
        #[cfg(unix)]
        stat: [
            m.dev() as _,
            m.ino() as _,
            m.nlink() as _,
            m.mtime() as _,
            m.mtime_nsec() as _,
            m.ctime() as _,
            m.ctime_nsec() as _,
        ],
        #[cfg(windows)]
        stat: [
            m.creation_time(),
            m.last_write_time(),
            m.file_attributes() as _,
        ],
    }
}
#[derive(Clone)]
pub(super) struct Grant {
    pub scope: Scope,
    pub info: Info,
    pub stamp: Identity,
    pub whole: Option<Id>,
    pub blocks: Vec<Id>,
    pub expires: Instant,
}
fn open(p: &Path) -> Result<File, Error> {
    if p.canonicalize()?.as_os_str() != p.as_os_str() || !p.symlink_metadata()?.is_file() {
        return Err(Stale);
    }
    let mut o = OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use nix::libc;
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        o.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let f = o.open(p)?;
    if !f.metadata()?.is_file() {
        return Err(Stale);
    }
    Ok(f)
}
pub(super) fn mime(p: &Path) -> Option<&'static str> {
    Some(
        match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "avif" => "image/avif",
            "pdf" => "application/pdf",
            "woff" => "font/woff",
            "woff2" => "font/woff2",
            "ttf" => "font/ttf",
            "otf" => "font/otf",
            _ => return None,
        },
    )
}
impl Grant {
    pub fn fresh(&self, f: &File) -> Result<(), Error> {
        let p = &self.info.path;
        if identity(&f.metadata().map_err(|_| Stale)?) != self.stamp
            || identity(&p.symlink_metadata().map_err(|_| Stale)?) != self.stamp
            || p.canonicalize().map_err(|_| Stale)?.as_os_str() != p.as_os_str()
        {
            return Err(Stale);
        }
        Ok(())
    }
    pub fn reopen(&self) -> Result<File, Error> {
        let f = open(&self.info.path).map_err(|_| Stale)?;
        self.fresh(&f)?;
        Ok(f)
    }
    pub fn capture(scope: Scope, path: PathBuf, id: Id) -> Result<Self, Error> {
        let mut f = open(&path)?;
        let stamp = identity(&f.metadata()?);
        let bytes = stamp.size;
        let mut data = Vec::new();
        let capped = bytes <= LIMIT as u64;
        let count = if capped { bytes } else { BLOCK as u64 };
        (&mut f).take(count).read_to_end(&mut data)?;
        if data.len() as u64 != count {
            return Err(Stale);
        }
        let binary = mime(&path).is_some()
            || data.contains(&0)
            || std::str::from_utf8(&data).is_err_and(|e| capped || e.error_len().is_some());
        let g = Self {
            scope,
            stamp,
            info: Info {
                path,
                directory: false,
                id: Some(id),
                bytes,
                binary,
            },
            whole: capped.then(|| Sha256::digest(&data).into()),
            blocks: data
                .chunks(BLOCK)
                .map(|b| Sha256::digest(b).into())
                .collect(),
            expires: Instant::now() + TTL,
        };
        g.fresh(&f)?;
        Ok(g)
    }
    pub fn verify(&self, f: &mut File) -> Result<Vec<u8>, Error> {
        let digest = self.whole.ok_or(TooLarge)?;
        let mut data = Vec::new();
        f.take(self.info.bytes + 1).read_to_end(&mut data)?;
        if Id::from(Sha256::digest(&data)) != digest {
            return Err(Stale);
        }
        self.fresh(f)?;
        Ok(data)
    }
}
#[derive(Default)]
pub struct Grants {
    pub(super) entries: Mutex<HashMap<Id, Grant>>,
}
impl Grants {
    pub fn resolve(&self, scope: &Scope, path: &Path) -> Result<Info, Error> {
        if scope.ssh || !path.is_absolute() || !scope.worktree.is_absolute() {
            return Err(Mismatch);
        }
        let path = path.canonicalize()?;
        if path.is_dir() {
            return Ok(Info {
                path,
                directory: true,
                id: None,
                bytes: 0,
                binary: false,
            });
        }
        let mut id = [0; 32];
        getrandom::fill(&mut id).map_err(|_| Io)?;
        let g = Grant::capture(scope.clone(), path, id)?;
        let info = g.info.clone();
        let mut map = self.entries.lock().map_err(|_| Io)?;
        map.retain(|_, g| g.expires > Instant::now());
        map.insert(id, g);
        Ok(info)
    }
    pub fn disconnect(&self, client: &str) {
        self.entries
            .lock()
            .unwrap()
            .retain(|_, g| g.scope.client.as_deref() != Some(client))
    }
    pub(super) fn checked(&self, id: Id, s: &Scope, p: &Path) -> Result<Grant, Error> {
        let map = self.entries.lock().map_err(|_| Io)?;
        let g = map
            .get(&id)
            .filter(|g| g.expires > Instant::now())
            .ok_or(Expired)?;
        if s.ssh || &g.scope != s || p.as_os_str() != g.info.path.as_os_str() {
            return Err(Mismatch);
        }
        Ok(g.clone())
    }
    pub(super) fn access<T>(
        &self,
        id: Id,
        s: &Scope,
        p: &Path,
        read: impl FnOnce(&Grant, &mut File) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let g = self.checked(id, s, p)?;
        let mut f = g.reopen()?;
        let result = read(&g, &mut f)?;
        g.fresh(&f)?;
        let mut map = self.entries.lock().map_err(|_| Io)?;
        let current = map
            .get_mut(&id)
            .filter(|x| x.expires > Instant::now())
            .ok_or(Expired)?;
        if current.stamp != g.stamp {
            return Err(Stale);
        }
        current.expires = Instant::now() + TTL;
        Ok(result)
    }
    pub fn stat(&self, id: Id, s: &Scope, p: &Path) -> Result<Info, Error> {
        self.access(id, s, p, |g, _| Ok(g.info.clone()))
    }
}
