#![deny(unsafe_code)]
use super::{RecoveryPlan, digest, now, private, sync_dir};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
};
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Sql(#[from] rusqlite::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("profile-state-revision-conflict: expected {expected}, actual {actual}")]
    Conflict { expected: u64, actual: u64 },
    #[error("profile-state-recovery-required")]
    Recovery(Box<RecoveryPlan>),
    #[error("corrupt-document: hash mismatch: {0}")]
    Corrupt(String),
    #[error("{0}")]
    Denied(&'static str),
}
pub type Result<T> = std::result::Result<T, Error>;
pub type Changes = BTreeMap<String, Option<String>>;
#[derive(Default, Debug)]
pub struct Snapshot {
    pub revision: u64,
    pub sections: BTreeMap<String, String>,
    pub damaged: Vec<String>,
}
#[derive(Debug, Clone)]
pub struct Dirty {
    pub revision: u64,
    pub sections: Vec<String>,
}
pub struct Profile {
    pub(super) db: Connection,
    pub(super) dir: PathBuf,
    pub(super) id: String,
    pub reclaimed: bool,
    events: Vec<mpsc::Sender<Dirty>>,
    _lease: Lease,
}
pub(super) fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(Error::Denied("unsafe path")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
pub(super) fn create(path: &Path) -> Result<File> {
    regular(path)?;
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    let f = opts.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let m = f.metadata()?;
        if m.nlink() != 1 || m.uid() != nix::unistd::geteuid().as_raw() {
            return Err(Error::Denied("unsafe owner"));
        }
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(f)
}
pub(super) struct Lease(File);
impl Drop for Lease {
    fn drop(&mut self) {
        // A forked child may still hold the descriptor until exec.
        let _ = self.0.unlock();
    }
}
pub(super) fn lease(dir: &Path, id: &str) -> Result<(Lease, bool)> {
    if id.len() > 128
        || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(Error::Denied("invalid-profile-id"));
    }
    private(dir)?;
    let file = create(&dir.join("profile.lock"))?;
    file.try_lock()
        .map_err(|_| Error::Denied("Profile state is in use or its owner is unverifiable"))?;
    let mut lease = Lease(file);
    let file = &mut lease.0;
    let stale = file.metadata()?.len() != 0;
    file.set_len(0)?;
    writeln!(file, "{} {}", std::process::id(), now())?;
    file.sync_all()?;
    Ok((lease, stale))
}
impl Drop for Profile {
    fn drop(&mut self) {
        let _ = self._lease.0.set_len(0);
    }
}
pub(super) fn inspect(path: &Path, id: &str) -> Result<(Snapshot, i64)> {
    if !regular(path)? {
        return Err(Error::Denied("missing"));
    }
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    if db.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))? != "ok" {
        return Err(Error::Denied("integrity"));
    }
    let version = db.query_row("pragma user_version", [], |r| r.get::<_, i64>(0))?;
    let owner = db.query_row("select profile_id from meta", [], |r| r.get::<_, String>(0))?;
    if owner != id {
        return Err(Error::Denied("identity-mismatch"));
    }
    if version < 3 {
        return Err(Error::Denied("schema"));
    }
    Ok((snapshot(&db)?, version))
}
fn snapshot(db: &Connection) -> Result<Snapshot> {
    let mut out = Snapshot {
        revision: db
            .query_row("select revision from meta", [], |r| r.get::<_, i64>(0))?
            .try_into()
            .map_err(|_| Error::Denied("invalid revision"))?,
        ..Default::default()
    };
    let mut q=db.prepare("select domain,payload,domain_version,revision,updated_at,content_hash from documents order by domain")?;
    let mut rows = q.query([])?;
    while let Some(row) = rows.next()? {
        let k: String = row.get(0)?;
        let raw: String = row.get(1)?;
        let rev: i64 = row.get(3)?;
        if row.get::<_, i64>(2)? < 1
            || rev <= 0
            || rev as u64 > out.revision
            || row.get::<_, i64>(4)? < 0
            || digest(&raw) != row.get::<_, String>(5)?
            || serde_json::from_str::<Value>(&raw).is_err()
        {
            out.damaged.push(k);
        } else {
            out.sections.insert(k, raw);
        }
    }
    Ok(out)
}
impl Profile {
    pub fn read_only(dir: &Path, id: &str) -> Result<Snapshot> {
        private(dir)?;
        Ok(inspect(&dir.join("profile.db"), id)?.0)
    }
    pub fn open(dir: &Path, id: &str) -> Result<Self> {
        let (lock, reclaimed) = lease(dir, id)?;
        let path = dir.join("profile.db");
        let marker = dir.join("profile.db.authority");
        let existing = regular(&path)?;
        for suffix in ["-wal", "-shm", "-journal"] {
            regular(&dir.join(format!("profile.db{suffix}")))?;
        }
        if existing
            || regular(&marker)?
            || fs::read_dir(dir)?
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("backup-"))
        {
            match inspect(&path, id) {
                Ok((s, v)) if s.damaged.is_empty() => {
                    if v > 3 {
                        return Err(Error::Denied("newer-schema"));
                    }
                }
                Err(e @ Error::Denied("identity-mismatch")) => return Err(e),
                _ => return Err(Error::Recovery(Box::new(RecoveryPlan::scan(dir, id)?))),
            }
        }
        create(&path)?;
        let db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        if !existing {
            db.execute_batch("PRAGMA auto_vacuum=INCREMENTAL; BEGIN IMMEDIATE; PRAGMA user_version=3; CREATE TABLE meta(profile_id TEXT NOT NULL, revision INTEGER NOT NULL); CREATE TABLE documents(domain TEXT PRIMARY KEY,payload TEXT NOT NULL,domain_version INTEGER NOT NULL,revision INTEGER NOT NULL,updated_at INTEGER NOT NULL,content_hash TEXT NOT NULL); CREATE TABLE parts(domain TEXT, ordinal INTEGER, path TEXT, value TEXT, PRIMARY KEY(domain,path));")?;
            db.execute("insert into meta values(?,0)", [id])?;
            db.execute_batch("COMMIT")?;
        }
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; PRAGMA checkpoint_fullfsync=ON; PRAGMA journal_size_limit=8388608;").map_err(|e|if e.sqlite_error().is_some_and(|x|matches!(x.extended_code,15|4618|4874|5130|5386)){Error::Denied("wal-shm-unsupported")}else{e.into()})?;
        create(&marker)?.sync_all()?;
        sync_dir(dir)?;
        Ok(Self {
            db,
            dir: dir.into(),
            id: id.into(),
            reclaimed,
            events: vec![],
            _lease: lock,
        })
    }
    pub fn subscribe(&mut self) -> mpsc::Receiver<Dirty> {
        let (tx, rx) = mpsc::channel();
        self.events.push(tx);
        rx
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        let s = snapshot(&self.db)?;
        if let Some(k) = s.damaged.first() {
            return Err(Error::Corrupt(k.clone()));
        }
        Ok(s)
    }
    pub fn commit(&mut self, expected: u64, changes: Changes) -> Result<u64> {
        let dirty = write(&mut self.db, expected, changes)?;
        if !dirty.sections.is_empty() {
            self.events.retain(|tx| tx.send(dirty.clone()).is_ok());
        }
        Ok(dirty.revision)
    }
}
pub(super) fn write(db: &mut Connection, expected: u64, changes: Changes) -> Result<Dirty> {
    if !db.is_autocommit() {
        return Err(Error::Denied("transaction-active"));
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = snapshot(&tx)?;
    let actual = current.revision;
    if actual != expected {
        return Err(Error::Conflict { expected, actual });
    }
    if current.damaged.iter().any(|k| !changes.contains_key(k)) {
        return Err(Error::Denied("unrepaired"));
    }
    let mut sections = vec![];
    let next = actual + 1;
    for (key, value) in changes {
        if key.is_empty() || key == "team:homes" || key == "agents" || key.starts_with("agents.") {
            return Err(Error::Denied("reserved domain"));
        }
        if !current.damaged.contains(&key) && current.sections.get(&key) == value.as_ref() {
            continue;
        }
        if let Some(raw) = value {
            let parsed: Value = serde_json::from_str(&raw)?;
            if (key == "settings" && parsed.get("agents").is_some())
                || parsed.get("team:homes").is_some()
            {
                return Err(Error::Denied("reserved partition"));
            }
            tx.execute(
                "insert or replace into documents values(?,?,1,?,?,?)",
                params![key, raw, next as i64, now() as i64, digest(&raw)],
            )?;
            parts(&tx, &key, &raw, &parsed)?;
        } else {
            tx.execute("delete from documents where domain=?", [&key])?;
            tx.execute("delete from parts where domain=?", [&key])?;
        }
        sections.push(key)
    }
    if sections.is_empty() {
        return Ok(Dirty {
            revision: actual,
            sections,
        });
    }
    tx.execute("update meta set revision=?", [next as i64])?;
    if let Err(e) = tx.commit() {
        if e.sqlite_error().is_some_and(|e| e.extended_code == 13) {
            return Err(e.into());
        }
        return Err(Error::Denied("profile-state-write-indeterminate"));
    }
    Ok(Dirty {
        revision: next,
        sections,
    })
}
fn parts(db: &Connection, key: &str, raw: &str, v: &Value) -> Result<()> {
    let depth = match key {
        "workspaceSessionsByHostId" | "remoteLayoutSnapshots" => 3,
        "workspaceSession" => 2,
        "worktreeMeta"
        | "worktreeMetaByIdentity"
        | "worktreeIdentityAliases"
        | "worktreeLineageById"
        | "workspaceLineageByChildKey"
        | "crossStoreLineageByChildKey"
        | "automationRuns" => 1,
        _ => return Ok(()),
    };
    fn emit(v: &Value, path: String, depth: usize, out: &mut Vec<(String, String)>) {
        if depth > 0 {
            if let Some(map) = v.as_object() {
                for (k, v) in map {
                    emit(
                        v,
                        format!("{path}/{}", k.replace('~', "~0").replace('/', "~1")),
                        depth - 1,
                        out,
                    )
                }
                return;
            }
            if let Some(a) = v.as_array() {
                for (i, v) in a.iter().enumerate() {
                    emit(v, format!("{path}/{i}"), depth - 1, out)
                }
                return;
            }
        }
        out.push((path, v.to_string()))
    }
    let mut entries = vec![];
    if v.to_string() == raw {
        emit(v, String::new(), depth, &mut entries)
    }
    for (i, (path, value)) in entries.iter().enumerate() {
        db.execute("insert into parts values(?,?,?,?) on conflict(domain,path) do update set ordinal=excluded.ordinal,value=excluded.value where ordinal!=excluded.ordinal or value!=excluded.value",params![key,i as i64,path,value])?;
    }
    db.execute(
        "delete from parts where domain=? and path not in (select value from json_each(?))",
        params![
            key,
            serde_json::to_string(&entries.iter().map(|x| &x.0).collect::<Vec<_>>())?
        ],
    )?;
    Ok(())
}
