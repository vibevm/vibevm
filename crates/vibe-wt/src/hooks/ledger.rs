//! Serialized index and status publication under the Git common directory.
use super::protocol::invalid;
use crate::error::{WtError, WtResult};
use chrono::Utc;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Status {
    pub schema: u8,
    pub run_id: String,
    pub worktree: String,
    pub phase: String,
    pub digest: String,
    pub state: String,
    pub updated: i64,
    pub command: usize,
    pub exit_code: Option<i32>,
    pub lost_bytes: u64,
    pub reason: Option<String>,
}
impl Status {
    pub(super) fn terminal(&self) -> bool {
        matches!(
            self.state.as_str(),
            "succeeded" | "failed" | "cancelled" | "orphaned"
        )
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Row {
    latest: String,
    active: Vec<String>,
    state: String,
}
#[derive(Serialize, Deserialize)]
struct Index {
    schema: u8,
    worktrees: BTreeMap<String, Row>,
}
pub(super) fn valid(id: &str) -> bool {
    id.len() == 20 && id.starts_with("run-") && id[4..].bytes().all(|c| c.is_ascii_alphanumeric())
}
fn plain(path: &Path, dir: bool) -> WtResult<()> {
    let m = fs::symlink_metadata(path).map_err(|e| WtError::io(path, e))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(invalid("refusing ledger reparse point"));
        }
    }
    if if dir { !m.is_dir() } else { !m.is_file() } {
        return Err(invalid("unexpected ledger file type"));
    }
    Ok(())
}
fn directory(path: &Path) -> WtResult<()> {
    let d = &mut fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        d.mode(0o700);
    }
    match d.create(path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(WtError::io(path, e)),
    }
    plain(path, true)
}
pub(super) fn root(common: &Path) -> WtResult<PathBuf> {
    if crate::git::strip_verbatim_prefix(
        &common.canonicalize().map_err(|e| WtError::io(common, e))?,
    ) != common
    {
        return Err(invalid("expected canonical git common directory"));
    }
    let v = common.join("vwt");
    directory(&v)?;
    let h = v.join("hooks");
    directory(&h)?;
    directory(&h.join("runs"))?;
    Ok(h)
}
pub(super) fn directory_for(h: &Path, id: &str) -> WtResult<PathBuf> {
    if !valid(id) {
        return Err(invalid("invalid run identifier"));
    }
    let d = h.join("runs").join(id);
    plain(&d, true)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = fs::metadata(&d).map_err(|e| WtError::io(&d, e))?;
        if m.mode() & 0o077 != 0 {
            return Err(invalid("run directory is not private"));
        }
    }
    Ok(d)
}
pub(super) fn allocate(h: &Path) -> WtResult<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("run-").rand_bytes(16);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder
        .tempdir_in(h.join("runs"))
        .map_err(|e| WtError::io(h, e))
}
pub(super) fn open(path: &Path, create: bool) -> WtResult<File> {
    if path.try_exists().map_err(|e| WtError::io(path, e))? {
        plain(path, false)?;
    }
    let mut o = OpenOptions::new();
    o.read(true).write(create).create(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .mode(0o600);
    }
    let f = o.open(path).map_err(|e| WtError::io(path, e))?;
    if !f.metadata().map_err(|e| WtError::io(path, e))?.is_file() {
        return Err(invalid("ledger entry must be a regular file"));
    }
    Ok(f)
}
fn read<T: DeserializeOwned>(p: &Path) -> WtResult<T> {
    let mut bytes = Vec::new();
    open(p, false)?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(p, e))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(invalid("ledger document too large"));
    }
    serde_json::from_slice(&bytes).map_err(|e| invalid(e.to_string()))
}
fn write(p: &Path, value: &impl Serialize) -> WtResult<()> {
    let mut tmp =
        tempfile::NamedTempFile::new_in(p.parent().ok_or_else(|| invalid("missing parent"))?)
            .map_err(|e| WtError::io(p, e))?;
    serde_json::to_writer(&mut tmp, value).map_err(|e| invalid(e.to_string()))?;
    tmp.flush()
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| WtError::io(p, e))?;
    tmp.persist(p).map_err(|e| WtError::io(p, e.error))?;
    Ok(())
}
pub(super) fn status(h: &Path, id: &str) -> WtResult<Status> {
    let s: Status = read(&directory_for(h, id)?.join("status.json"))?;
    if s.schema != 1 || s.run_id != id {
        return Err(invalid("ledger identity mismatch"));
    }
    Ok(s)
}
fn index(h: &Path) -> WtResult<Index> {
    let p = h.join("index.json");
    if !p.try_exists().map_err(|e| WtError::io(&p, e))? {
        return Ok(Index {
            schema: 1,
            worktrees: BTreeMap::new(),
        });
    }
    let i: Index = read(&p)?;
    if i.schema != 1 {
        return Err(invalid("unknown index schema"));
    }
    Ok(i)
}
pub(super) fn snapshot(h: &Path) -> WtResult<serde_json::Value> {
    serde_json::to_value(index(h)?).map_err(|e| invalid(e.to_string()))
}
pub(super) fn publish(h: &Path, s: &mut Status, state: &str) -> WtResult<()> {
    let guard = open(&h.join("index.lock"), true)?;
    guard.lock().map_err(|e| WtError::io(h, e))?;
    let mut idx = index(h)?;
    let row = idx.worktrees.entry(s.worktree.clone()).or_default();
    if state == "queued" {
        if !row.active.is_empty() {
            return Err(invalid("another pipeline is active for this worktree"));
        }
        row.latest = s.run_id.clone();
        row.active.push(s.run_id.clone());
    } else if !row.active.contains(&s.run_id) {
        return Err(invalid("run no longer active"));
    }
    s.state = state.into();
    s.updated = Utc::now().timestamp();
    if s.terminal() {
        row.active.retain(|i| i != &s.run_id);
    }
    if row.latest == s.run_id {
        row.state = state.into();
    }
    if idx
        .worktrees
        .values()
        .map(|r| r.active.len())
        .sum::<usize>()
        > 32
    {
        return Err(invalid("32 active hook runs; wait before retrying"));
    }
    write(&directory_for(h, &s.run_id)?.join("status.json"), s)?;
    write(&h.join("index.json"), &idx)
}
pub(super) fn prune(h: &Path) -> WtResult<()> {
    let guard = open(&h.join("index.lock"), true)?;
    guard.lock().map_err(|e| WtError::io(h, e))?;
    let mut idx = index(h)?;
    let mut done = Vec::new();
    for entry in fs::read_dir(h.join("runs")).map_err(|e| WtError::io(h, e))? {
        let e = entry.map_err(|e| WtError::io(h, e))?;
        let id = e.file_name().to_string_lossy().into_owned();
        if !valid(&id) || !e.path().join("status.json").exists() {
            continue;
        }
        let s = status(h, &id)?;
        if !s.terminal() {
            continue;
        }
        let mut size = 0;
        for f in fs::read_dir(e.path()).map_err(|e| WtError::io(h, e))? {
            let f = f.map_err(|e| WtError::io(h, e))?;
            size += fs::symlink_metadata(f.path())
                .map_err(|e| WtError::io(h, e))?
                .len();
        }
        done.push((s.updated, id, size));
    }
    done.sort_unstable_by(|a, b| b.cmp(a));
    let mut bytes = 0u64;
    for (i, (t, id, size)) in done.into_iter().enumerate() {
        bytes = bytes.saturating_add(size);
        if i >= 1000
            || bytes > 256 * 1024 * 1024
            || Utc::now().timestamp().saturating_sub(t) > 7 * 86400
        {
            fs::remove_dir_all(directory_for(h, &id)?).map_err(|e| WtError::io(h, e))?;
            idx.worktrees
                .retain(|_, r| r.latest != id || !r.active.is_empty());
        }
    }
    write(&h.join("index.json"), &idx)
}
