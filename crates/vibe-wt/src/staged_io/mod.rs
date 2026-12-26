//! Host-owned staged transfers. Drive expire from the host timer.
#![deny(unsafe_code)]
mod download;
mod import;
pub use download::*;
pub use import::*;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use tempfile::NamedTempFile;
use vibe_safefs::Project;

pub const CHUNK: usize = 384 * 1024;
pub const MAX_SAVE: u64 = 50 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub connection: String,
    pub principal: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Save,
    Upload,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransferId(u64);
impl TransferId {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("staged-save-limit")]
    Limit,
    #[error("staged-save-unavailable")]
    Unavailable,
    #[error("out-of-order")]
    OutOfOrder,
    #[error("incomplete-save")]
    Incomplete,
    #[error("unknown-transfer")]
    Unknown,
    #[error("target-moved")]
    Moved,
    #[error("base changed or destination taken")]
    Conflict,
    #[error("invalid UTF-8")]
    Encoding,
    #[error("invalid path")]
    Path,
    #[error(transparent)]
    Io(#[from] io::Error),
}
type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub modified: SystemTime,
    pub digest: [u8; 32],
}
impl Base {
    pub fn read(path: &Path) -> Result<Self> {
        let mut f = regular(path)?;
        let modified = f.metadata()?.modified()?;
        let mut h = Sha256::new();
        io::copy(&mut f, &mut h)?;
        Ok(Self {
            modified,
            digest: h.finalize().into(),
        })
    }
}
fn regular(path: &Path) -> Result<File> {
    crate::ops_trash::open_regular_nofollow(path, false, None).map_err(|_| Error::Path)
}
fn resolve(root: &Path, path: &Path) -> Result<PathBuf> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(Error::Path);
    }
    let p = root.join(path);
    let real = match p.symlink_metadata() {
        Ok(_) => p.canonicalize()?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => p
            .parent()
            .ok_or(Error::Path)?
            .canonicalize()?
            .join(p.file_name().ok_or(Error::Path)?),
        Err(e) => return Err(e.into()),
    };
    let rel = real.strip_prefix(root).map_err(|_| Error::Path)?;
    if rel.as_os_str().is_empty() || rel.iter().any(|c| c.eq_ignore_ascii_case(".git")) {
        return Err(Error::Path);
    }
    Ok(real)
}
// All workspace instances in one process share the same reservations.
static ACTIVE: Mutex<Vec<(TransferId, String, u64)>> = Mutex::new(Vec::new());
struct Reservation(TransferId);
impl Reservation {
    fn reserve(owner: &Owner, size: u64) -> Result<Self> {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        let owned = active.iter().filter(|(_, c, _)| c == &owner.connection);
        if size > MAX_SAVE
            || active.len() >= 8
            || owned.clone().count() >= 2
            || owned.map(|x| x.2).sum::<u64>() + size > 2 * MAX_SAVE
            || active.iter().map(|x| x.2).sum::<u64>() + size > 8 * MAX_SAVE
        {
            return Err(Error::Limit);
        }
        let id = TransferId::new();
        active.push((id, owner.connection.clone(), size));
        Ok(Self(id))
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|x| x.0 != self.0)
    }
}
struct Pending {
    owner: Owner,
    kind: Kind,
    requested: PathBuf,
    target: PathBuf,
    base: Option<Base>,
    size: u64,
    written: u64,
    temp: NamedTempFile,
    last: Instant,
    _slot: Reservation,
}
/// One private process directory per workspace. A live lease protects peers even on PID reuse.
pub struct Staging {
    root: PathBuf,
    pending: HashMap<TransferId, Pending>,
    _lease: File,
    dir: tempfile::TempDir,
}
impl Staging {
    /// `private` must be a dedicated, user-private staging parent.
    pub fn open(workspace: &Path, private: &Path) -> Result<Self> {
        let root = workspace.canonicalize()?;
        let setup = || -> io::Result<_> {
            let parent = Project::open(private)
                .and_then(|p| p.root_dir())
                .map_err(io::Error::other)?;
            parent.verify_user_private().map_err(io::Error::other)?;
            let lock = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(private.join(".sweep"))?;
            lock.lock()?;
            for entry in fs::read_dir(private)? {
                let entry = entry?;
                let name = entry.file_name();
                let Some(pid) = name
                    .to_str()
                    .and_then(|s| s.strip_prefix("stage-"))
                    .and_then(|s| s.split_once('-'))
                    .and_then(|(p, _)| p.parse::<u32>().ok())
                else {
                    continue;
                };
                if !entry.file_type()?.is_dir() {
                    continue;
                }
                #[cfg(target_os = "linux")]
                if pid != std::process::id() && Path::new("/proc").join(pid.to_string()).exists() {
                    continue;
                }
                let lease = File::open(entry.path().join("lease"));
                match lease {
                    Ok(f) if f.try_lock().is_ok() => fs::remove_dir_all(entry.path())?,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        fs::remove_dir_all(entry.path())?
                    }
                    _ => {}
                }
            }
            let mut builder = tempfile::Builder::new();
            let prefix = format!("stage-{}-", std::process::id());
            builder.prefix(&prefix);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                builder.permissions(fs::Permissions::from_mode(0o700));
            }
            let dir = builder.tempdir_in(private)?;
            Project::open(dir.path())
                .and_then(|p| p.root_dir())
                .and_then(|d| d.reharden_user_private())
                .map_err(io::Error::other)?;
            let lease = File::create_new(dir.path().join("lease"))?;
            lease.lock()?;
            Ok((dir, lease))
        };
        let (dir, _lease) = setup().map_err(|_| Error::Unavailable)?;
        Ok(Self {
            root,
            pending: HashMap::new(),
            dir,
            _lease,
        })
    }
    /// None means the destination must still be absent at publication.
    pub fn begin(
        &mut self,
        owner: Owner,
        kind: Kind,
        path: &Path,
        size: u64,
        base: Option<Base>,
    ) -> Result<TransferId> {
        self.expire(Instant::now());
        let slot = Reservation::reserve(&owner, size)?;
        let id = slot.0;
        let target = resolve(&self.root, path)?;
        if kind == Kind::Upload && base.is_some() {
            return Err(Error::Conflict);
        }
        if base.is_none() && target.try_exists()? {
            return Err(Error::Conflict);
        }
        let temp = NamedTempFile::new_in(self.dir.path()).map_err(|_| Error::Unavailable)?;
        self.pending.insert(
            id,
            Pending {
                owner,
                kind,
                requested: path.into(),
                target,
                base,
                size,
                written: 0,
                temp,
                last: Instant::now(),
                _slot: slot,
            },
        );
        Ok(id)
    }
    fn get(&mut self, id: TransferId, owner: &Owner, kind: Kind) -> Result<&mut Pending> {
        self.expire(Instant::now());
        self.pending
            .get_mut(&id)
            .filter(|p| &p.owner == owner && kind == p.kind)
            .ok_or(Error::Unknown)
    }
    pub fn chunk(
        &mut self,
        id: TransferId,
        owner: &Owner,
        kind: Kind,
        offset: u64,
        bytes: &[u8],
    ) -> Result<()> {
        let p = self.get(id, owner, kind)?;
        if bytes.is_empty()
            || bytes.len() > CHUNK
            || offset != p.written
            || bytes.len() as u64 > p.size - offset
        {
            return Err(Error::OutOfOrder);
        }
        if let Err(e) = p.temp.write_all(bytes) {
            self.pending.remove(&id);
            return Err(e.into());
        }
        p.written += bytes.len() as u64;
        p.last = Instant::now();
        Ok(())
    }
    pub fn abort(&mut self, id: TransferId, owner: &Owner, kind: Kind) -> Result<()> {
        self.get(id, owner, kind)?;
        self.pending.remove(&id);
        Ok(())
    }
    pub fn disconnect(&mut self, connection: &str) {
        self.pending.retain(|_, p| p.owner.connection != connection)
    }
    pub fn expire(&mut self, now: Instant) {
        self.pending
            .retain(|_, p| now.saturating_duration_since(p.last) < Duration::from_secs(120))
    }
    /// Exclusive borrow serializes appends with commit. Every commit consumes the transfer.
    pub fn commit(&mut self, id: TransferId, owner: &Owner, kind: Kind) -> Result<()> {
        self.get(id, owner, kind)?;
        let mut p = self.pending.remove(&id).ok_or(Error::Unknown)?;
        if p.written != p.size || p.temp.as_file().metadata()?.len() != p.size {
            return Err(Error::Incomplete);
        }
        p.temp.rewind()?;
        let mut bytes = Vec::with_capacity(p.size as usize);
        p.temp.take(p.size + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != p.size {
            return Err(Error::Incomplete);
        }
        if kind == Kind::Save {
            std::str::from_utf8(&bytes).map_err(|_| Error::Encoding)?;
        }
        let project = Project::open(&self.root).map_err(|_| Error::Moved)?;
        let mut parent = project.root_dir().map_err(|_| Error::Moved)?;
        let mut parts = p
            .target
            .strip_prefix(&self.root)
            .map_err(|_| Error::Moved)?
            .iter();
        let name = parts
            .next_back()
            .and_then(|n| n.to_str())
            .ok_or(Error::Path)?;
        for part in parts {
            parent = parent
                .open_child(part.to_str().ok_or(Error::Path)?)
                .map_err(|_| Error::Moved)?;
        }
        if resolve(&self.root, &p.requested).map_err(|_| Error::Moved)? != p.target {
            return Err(Error::Moved);
        }
        if let Some(base) = p.base {
            if Base::read(&p.target).ok() != Some(base) {
                return Err(Error::Conflict);
            }
            #[cfg(unix)]
            let mode = {
                use std::os::unix::fs::PermissionsExt;
                Some(p.target.metadata()?.permissions().mode() & 0o777)
            };
            #[cfg(not(unix))]
            let mode = None;
            project
                .write_atomic_in_with_mode(&parent, name, &bytes, mode)
                .map_err(io::Error::other)?;
        } else {
            project
                .publish_new_in(&parent, name, &bytes)
                .map_err(|_| Error::Conflict)?;
        }
        Ok(())
    }
}
