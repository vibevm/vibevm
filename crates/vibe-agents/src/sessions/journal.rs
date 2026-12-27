#![deny(unsafe_code)]
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("Free disk space before reopening the journal")]
    DiskFull,
    #[error("Corrupt journal")]
    Corrupt,
    #[error("Journal busy or unavailable")]
    Unavailable,
    #[error("Unsupported schema")]
    Unsupported,
    #[error("Newer journal is read only")]
    ReadOnly,
    #[error("Invalid message")]
    Invalid,
    #[error("Unreadable journal prefix")]
    Unreadable,
    #[error("Writer not attached")]
    NotAttached,
    #[error("Operation conflict")]
    Conflict,
    #[error("Operation withdrawn")]
    Withdrawn,
    #[error("Writer fence expired")]
    Stale,
    #[error("Launch failed before process creation")]
    Processless,
    #[error("Chat unavailable: {0}")]
    ChatDeclined(String),
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error().map(|e| e.extended_code & 255) {
            Some(13) => Self::DiskFull,
            Some(11 | 26) => Self::Corrupt,
            _ => Self::Unavailable,
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::StorageFull {
            Self::DiskFull
        } else {
            Self::Unavailable
        }
    }
}
pub type Result<T> = std::result::Result<T, Error>;
pub(super) fn private_file(p: &Path) -> Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    let f = opts.open(p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if f.metadata()?.nlink() != 1 {
            return Err(Error::Unavailable);
        }
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS sessions(id TEXT PRIMARY KEY,record BLOB NOT NULL,fence INTEGER NOT NULL,writer TEXT,epoch INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS events(session TEXT REFERENCES sessions(id),seq INTEGER NOT NULL,body BLOB NOT NULL,PRIMARY KEY(session,seq));
CREATE TABLE IF NOT EXISTS activity(session TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,started INTEGER,last INTEGER);
CREATE TRIGGER IF NOT EXISTS start_session AFTER INSERT ON sessions BEGIN INSERT INTO activity VALUES(new.id,unixepoch()*1000,unixepoch()*1000); END;
CREATE TRIGGER IF NOT EXISTS update_session AFTER INSERT ON events BEGIN UPDATE activity SET last=unixepoch()*1000 WHERE session=new.session; END;
CREATE TABLE IF NOT EXISTS metrics(session TEXT,seq INTEGER,at_ms INTEGER,body BLOB,PRIMARY KEY(session,seq),FOREIGN KEY(session,seq) REFERENCES events(session,seq));
CREATE INDEX IF NOT EXISTS metric_time ON metrics(at_ms);
CREATE TABLE IF NOT EXISTS receipts(session TEXT REFERENCES sessions(id),op TEXT,hash BLOB,result BLOB,PRIMARY KEY(session,op));
CREATE TABLE IF NOT EXISTS outlines(session TEXT PRIMARY KEY REFERENCES sessions(id),version INTEGER,body BLOB);
CREATE TABLE IF NOT EXISTS queue(session TEXT REFERENCES sessions(id),seq INTEGER,body BLOB,PRIMARY KEY(session,seq));
CREATE TABLE IF NOT EXISTS leases(session TEXT REFERENCES sessions(id),kind TEXT,owner TEXT,PRIMARY KEY(session,kind));
CREATE TABLE IF NOT EXISTS claims(key TEXT PRIMARY KEY,session TEXT REFERENCES sessions(id),retired INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS outcomes(session TEXT REFERENCES sessions(id),seq INTEGER,body BLOB,PRIMARY KEY(session,seq));
CREATE TABLE IF NOT EXISTS tabs(session TEXT PRIMARY KEY REFERENCES sessions(id),position INTEGER);
CREATE INDEX IF NOT EXISTS tabs_order ON tabs(position);
PRAGMA user_version=1;";
pub struct Journal {
    pub(super) db: Mutex<Connection>,
    pub read_only: bool,
    checkpoint: Mutex<Worker>,
}
fn version(db: &Connection) -> Result<i64> {
    Ok(db.query_row("pragma user_version", [], |r| r.get(0))?)
}
impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        let worker = Mutex::new(Worker::new(path.to_owned()));
        if path.try_exists()? {
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            match version(&db)? {
                2.. => {
                    return Ok(Self {
                        db: Mutex::new(db),
                        read_only: true,
                        checkpoint: worker,
                    });
                }
                ..0 => return Err(Error::Unsupported),
                _ => {}
            }
        }
        private_file(path)?;
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        match version(&db)? {
            0 => db.execute_batch("PRAGMA auto_vacuum=INCREMENTAL;")?,
            1 => {}
            _ => return Err(Error::Unsupported),
        }
        let mode: String = db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        if mode != "wal" {
            return Err(Error::Unavailable);
        }
        db.execute_batch("PRAGMA foreign_keys=ON;PRAGMA synchronous=NORMAL;PRAGMA checkpoint_fullfsync=ON;PRAGMA journal_size_limit=134217728;PRAGMA wal_autocheckpoint=0;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !matches!(version(&tx)?, 0 | 1) {
            return Err(Error::Unsupported);
        }
        tx.execute_batch(SCHEMA)?;
        tx.commit()?;
        Ok(Self {
            db: Mutex::new(db),
            read_only: false,
            checkpoint: worker,
        })
    }
    pub(super) fn write<T>(&self, apply: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        let mut db = self.db.lock().map_err(|_| Error::Unavailable)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = apply(&tx)?;
        tx.commit()?;
        drop(db);
        let _ = self.checkpoint();
        Ok(result)
    }
    pub fn checkpoint(&self) -> Result<()> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        self.checkpoint
            .lock()
            .map_err(|_| Error::Unavailable)?
            .request()
    }
    pub fn replay(&self, id: &str, after: i64, limit: usize) -> Result<Page> {
        let db = self.db.lock().map_err(|_| Error::Unavailable)?;
        replay(&db, id, after, limit)
    }
    pub fn outline(&self, id: &str) -> Result<Vec<String>> {
        self.write(|tx| {
            let cached: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT body FROM outlines WHERE session=? AND version=3",
                    [id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(raw) = cached
                && let Ok(v) = serde_json::from_slice(&raw)
            {
                return Ok(v);
            }
            let page = replay(tx, id, 0, usize::MAX)?;
            if page.truncated {
                return Err(Error::Unreadable);
            }
            let lines = page
                .events
                .iter()
                .map(|e| e.text().chars().take(128).collect())
                .collect::<Vec<String>>();
            tx.execute(
                "INSERT OR REPLACE INTO outlines VALUES(?,3,?)",
                params![id, encode(&lines)?],
            )?;
            Ok(lines)
        })
    }
}
pub(super) fn encode<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(v).map_err(|_| Error::Invalid)
}
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Block {
    Text {
        text: String,
    },
    Image {
        path: Option<String>,
        url: Option<String>,
    },
}
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub role: String,
    pub blocks: Vec<Block>,
    pub skills: Option<Vec<String>>,
}
impl Prompt {
    pub fn validate(&self) -> Result<()> {
        if self.role != "user"
            || !(1..=64).contains(&self.blocks.len())
            || self
                .skills
                .as_ref()
                .is_some_and(|s| !(1..=16).contains(&s.len()))
            || encode(&self.blocks)?.len() > 256 * 1024
            || self.blocks.iter().any(|b| match b {
                Block::Text { .. } => false,
                Block::Image { path, url } => match (path, url) {
                    (Some(p), None) | (None, Some(p)) => p.is_empty() || p.chars().count() > 4096,
                    _ => true,
                },
            })
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub enum Event {
    Send {
        prompt: Prompt,
        target: Option<String>,
    },
    Stage(Option<String>),
    Compact(String),
    Preview(String),
    Approval {
        question: String,
        options: Vec<String>,
    },
    Questions(Vec<String>),
    Answer {
        request: i64,
        choice: u8,
    },
    Output(String),
}
impl Event {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Send { prompt, .. } => return prompt.validate(),
            Self::Compact(s) if s.len() > 256 * 1024 => {}
            Self::Preview(_) if encode(self)?.len() > 96 * 1024 => {}
            Self::Approval { options, .. } if options.len() > 64 => {}
            Self::Questions(q) if q.len() > 4 => {}
            Self::Answer { choice, .. } if !(1..=64).contains(choice) => {}
            _ => return Ok(()),
        }
        Err(Error::Invalid)
    }
    pub fn text(&self) -> String {
        match self {
            Self::Send { prompt, .. } => prompt
                .blocks
                .iter()
                .filter_map(|b| {
                    if let Block::Text { text } = b {
                        Some(text.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join(" "),
            Self::Preview(s) | Self::Output(s) | Self::Compact(s) => s.clone(),
            Self::Approval { question, .. } => question.clone(),
            Self::Questions(q) => q.join(" "),
            _ => String::new(),
        }
    }
}
#[derive(Debug, Serialize)]
pub struct Page {
    pub events: Vec<Event>,
    pub boundary: i64,
    pub truncated: bool,
}
pub(super) fn replay(db: &Connection, id: &str, after: i64, limit: usize) -> Result<Page> {
    let mut p = Page {
        events: vec![],
        boundary: after,
        truncated: false,
    };
    let mut stmt = db.prepare(
        "SELECT seq,cast(body as blob) FROM events WHERE session=? AND seq>? ORDER BY seq LIMIT ?",
    )?;
    let mut rows = stmt.query(params![id, after, limit.min(i64::MAX as usize) as i64])?;
    while let Some(row) = rows.next()? {
        let n: i64 = row.get(0)?;
        let raw: Vec<u8> = row.get(1)?;
        let Ok(e) = serde_json::from_slice::<Event>(&raw) else {
            p.truncated = true;
            break;
        };
        if n != p.boundary + 1 || e.validate().is_err() {
            p.truncated = true;
            break;
        }
        p.events.push(e);
        p.boundary = n;
    }
    Ok(p)
}
struct Worker {
    path: PathBuf,
    lane: Option<(mpsc::SyncSender<()>, thread::JoinHandle<()>)>,
}
impl Worker {
    fn new(path: PathBuf) -> Self {
        Self { path, lane: None }
    }
    fn request(&mut self) -> Result<()> {
        if let Some((tx, _)) = &self.lane
            && !matches!(tx.try_send(()), Err(mpsc::TrySendError::Disconnected(_)))
        {
            return Ok(());
        }
        self.close();
        let path = self.path.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let join = thread::Builder::new()
            .name("journal-checkpoint".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    if let Ok(db) =
                        Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)
                        && matches!(version(&db), Ok(1))
                    {
                        let _ = db.execute_batch("PRAGMA wal_checkpoint(PASSIVE)");
                    }
                }
            })?;
        tx.send(()).map_err(|_| Error::Unavailable)?;
        self.lane = Some((tx, join));
        Ok(())
    }
    fn close(&mut self) {
        if let Some((tx, j)) = self.lane.take() {
            drop(tx);
            let _ = j.join();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.close()
    }
}
