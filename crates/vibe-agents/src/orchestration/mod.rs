#![deny(unsafe_code)]
//! Run aggregates are written together with resource authority and recovery receipts.
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
mod dag;
mod recovery;
mod validation;
pub use validation::validate;
mod lifecycle;
pub use lifecycle::*;
mod host;
mod mail;
mod projection;
pub mod store;
mod workers;
pub use host::*;
pub use mail::{MAIL_TYPES, retry_completion, wake};
pub use projection::ApprovalStream;
pub use workers::*;
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    DispatchGuidance(String),
    #[error("storage error")]
    Sql(#[from] rusqlite::Error),
    #[error("io error")]
    Io(#[from] std::io::Error),
    #[error("invalid data")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
const BAD: Error = Error::Invalid("invalid_argument");
const NO: Error = Error::Invalid("forbidden");
const MISSING: Error = Error::Invalid("not_found");
fn warning(event: &str) {
    eprintln!(
        "{}",
        json!({"level":"warn","component":"orchestration","event":event})
    );
}
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
pub(crate) fn hash(bytes: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
pub(crate) fn nonce() -> Result<String> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Invalid("entropy"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn req<'a>(p: &'a Value, k: &str) -> Result<&'a str> {
    p[k].as_str().filter(|s| !s.trim().is_empty()).ok_or(BAD)
}
fn opt<'a>(p: &'a Value, k: &str) -> Result<Option<&'a str>> {
    p.get(k).map(|_| req(p, k)).transpose()
}
fn page(p: &Value, rows: Vec<Value>, default: usize) -> Result<Value> {
    let start = match p.get("cursor") {
        None => 0,
        Some(c) => c
            .as_u64()
            .or_else(|| c.as_str()?.trim_start_matches('p').parse().ok())
            .ok_or(BAD)? as usize,
    };
    let n = match p.get("limit") {
        None => default,
        Some(n) => n.as_u64().filter(|n| (1..=1000).contains(n)).ok_or(BAD)? as usize,
    };
    let end = start.saturating_add(n);
    let cursor = (end < rows.len()).then(|| format!("p{end}"));
    Ok(json!({"items":rows.into_iter().skip(start).take(n).collect::<Vec<_>>(),"cursor":cursor}))
}
#[derive(Clone, Copy)]
pub struct Actor<'a> {
    pub session: &'a str,
    pub person: bool,
}
#[derive(Serialize, Deserialize, Default)]
struct Run {
    id: String,
    objective: String,
    coordinator: String,
    generation: i64,
    status: String,
    tasks: Vec<Task>,
    mail: Vec<Value>,
    gates: Vec<Value>,
    workers: Vec<Worker>,
    approvals: Vec<Value>,
    removed: Vec<Value>,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    #[serde(rename = "planned", alias = "scheduled")]
    Scheduled,
    #[serde(alias = "in-progress")]
    InProgress,
    WaitingForYou,
    Done,
    Cancelled,
}
#[derive(Serialize, Deserialize, Default)]
pub struct Task {
    pub id: String,
    pub item: i64,
    pub brief: String,
    pub title: String,
    pub dependencies: Vec<String>,
    pub parent: Option<String>,
    pub status: Status,
    pub result: Option<String>,
    pub completed_ms: Option<i64>,
    pub note: Option<String>,
    pub failed: bool,
}
#[derive(Serialize, Deserialize, Default)]
struct Worker {
    id: String,
    task: String,
    attempt: usize,
    session: String,
    manager: String,
    host: String,
    agent: String,
    worktree: String,
    incarnation: String,
    depth: u64,
    started: i64,
    ended: Option<i64>,
    outcome: String,
    state: String,
    deadline: Option<i64>,
    working: bool,
    acked: bool,
    escalations: u32,
    observation: Value,
    flags: Option<Vec<String>>,
}
impl Worker {
    fn active(&self) -> bool {
        self.ended.is_none()
    }
}
impl Run {
    fn manager(&self, a: Actor) -> bool {
        a.person || self.coordinator == a.session
    }
    fn task(&self, id: &str) -> Result<&Task> {
        self.tasks.iter().find(|t| t.id == id).ok_or(MISSING)
    }
    fn worker(&self, id: &str) -> Result<&Worker> {
        self.workers.iter().find(|w| w.id == id).ok_or(MISSING)
    }
    fn save(&self, c: &Connection) -> Result<()> {
        c.execute("INSERT INTO runs(id,data) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET data=excluded.data",params![self.id,serde_json::to_string(self)?])?;
        Ok(())
    }
    fn summary(&self) -> Value {
        json!({"id":self.id,"run":self.id,"objective":self.objective,"coordinator":self.coordinator,"generation":self.generation,"status":self.status})
    }
}
fn runs(c: &Connection) -> Result<Vec<Run>> {
    let mut stmt = c.prepare("SELECT data FROM runs ORDER BY rowid DESC")?;
    stmt.query_map([], |r| r.get::<_, String>(0))?
        .map(|s| Ok(serde_json::from_str(&s?)?))
        .collect()
}
pub struct Engine {
    db: Mutex<Connection>,
    pub read_only: bool,
    pub recovered_ms: i64,
    pub policy: Policy,
    pub host: Box<dyn Host>,
}
impl Engine {
    pub fn open(dir: &Path) -> Result<Self> {
        let (db, read_only, recovered_ms) = store::open(dir)?;
        let engine = Self {
            db: Mutex::new(db),
            read_only,
            recovered_ms,
            policy: Policy::from_settings(&crate::catalog::settings::global()["orchestration"]),
            host: Box::new(Offline),
        };
        if !read_only {
            engine.reconcile()?;
        }
        Ok(engine)
    }
    /// A UI observer never owns process recovery, migrations or database creation.
    pub fn observer(dir: &Path) -> Result<Self> {
        use rusqlite::OpenFlags;
        let db = Connection::open_with_flags(
            dir.join("orch.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        Ok(Self {
            db: Mutex::new(db),
            read_only: true,
            recovered_ms: 0,
            policy: Policy::default(),
            host: Box::new(Offline),
        })
    }
    pub fn memory() -> Result<Self> {
        Ok(Self {
            db: Mutex::new(store::memory()?),
            read_only: false,
            recovered_ms: 0,
            policy: Policy::default(),
            host: Box::new(Offline),
        })
    }
    pub fn owner_env_allowed(&self, created: Option<i64>) -> bool {
        self.recovered_ms == 0 || created.is_some_and(|t| t > self.recovered_ms)
    }
    pub fn call(&self, a: Actor, m: &str, p: &Value) -> Result<Value> {
        self.call_until(a, m, p, &AtomicBool::new(false))
    }
    pub fn call_until(&self, a: Actor, m: &str, p: &Value, cancel: &AtomicBool) -> Result<Value> {
        let result = self.wait_for(a, m, p, cancel);
        if matches!(result, Err(Error::Invalid(_))) {
            match (m, p["type"].as_str()) {
                ("send", Some("escalation")) => warning("rejected_escalation"),
                ("send", Some("decision_gate")) | ("gate_create", _) => {
                    warning("rejected_decision_gate")
                }
                _ => {}
            }
        }
        result
    }
    fn wait_for(&self, a: Actor, m: &str, p: &Value, cancel: &AtomicBool) -> Result<Value> {
        validate(m, p)?;
        if a.session.trim().is_empty() || !p.is_object() {
            return Err(BAD);
        }
        let timeout = match p.get("timeout_ms") {
            Some(v) => v.as_u64().filter(|v| *v <= 1800000).ok_or(BAD)?,
            None => 600000,
        };
        let start = Instant::now();
        let mut arg = p.clone();
        let mut method = m;
        loop {
            let mut v = self.once(a, method, &arg)?;
            let waiting = match m {
                "ask" => {
                    (p["wait"] == true || p.get("resume").is_some()) && v["status"] == "pending"
                }
                "check" => p["wait"] == true && v["items"] == json!([]),
                _ => false,
            };
            if !waiting {
                return Ok(v);
            }
            if cancel.load(Ordering::Acquire) {
                if m == "ask" {
                    return self.cancel_question(a, req(&v, "id")?);
                }
                v["status"] = json!("cancelled");
                v["reason"] = json!("connection lost");
                return Ok(v);
            }
            if start.elapsed() >= Duration::from_millis(timeout) {
                v["status"] = json!("timeout");
                v["timed_out"] = json!(true);
                v["timeout_ms"] = json!(timeout);
                if m == "ask" {
                    v["resume_hint"] = json!(format!(
                        "--resume {} --timeout-ms {timeout}",
                        req(&v, "id")?
                    ))
                }
                return Ok(v);
            }
            if m == "ask" {
                arg = json!({"resume":v["id"],"run":v["run"]});
                method = "ask";
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    fn once(&self, a: Actor, m: &str, p: &Value) -> Result<Value> {
        let write = records_request(m, p);
        // Resume can retire an inactive question but must never cache a poll receipt.
        let resume = m == "ask" && p.get("resume").is_some();
        if (write || resume) && self.read_only {
            return Err(Error::Invalid("version_skew"));
        }
        let mut db = self.db.lock().map_err(|_| Error::Invalid("offline"))?;
        let tx = db.transaction_with_behavior(if write || resume {
            rusqlite::TransactionBehavior::Immediate
        } else {
            rusqlite::TransactionBehavior::Deferred
        })?;
        let key = if write || m == "request_show" {
            req(p, "request")?
        } else {
            ""
        };
        let fingerprint = hash(serde_json::to_vec(&(a.person, m, p))?);
        if !key.is_empty() {
            let prev = tx
                .query_row(
                    "SELECT fingerprint,receipt FROM request_key WHERE actor=? AND id=?",
                    [a.session, key],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?;
            if let Some((f, v)) = prev {
                if m != "request_show" && f != fingerprint {
                    return Err(Error::Invalid("request_conflict"));
                }
                return Ok(serde_json::from_str(&v)?);
            }
            if m == "request_show" {
                return Err(MISSING);
            }
        }
        let v = self.perform(&tx, a, m, p, write)?;
        if write
            && !(m == "check" && p["wait"] == true && v["items"] == json!([]))
            && v["consent_required"] != true
        {
            tx.execute(
                "INSERT INTO request_key VALUES(?,?,?,?)",
                params![a.session, key, fingerprint, v.to_string()],
            )?;
        }
        tx.commit()?;
        Ok(v)
    }
}
/// Whether this invocation participates in mutation receipt recovery.
pub fn records_request(m: &str, p: &Value) -> bool {
    match m {
        "request_show" | "run_list" | "run_current" | "run_show" | "task_list" | "inbox"
        | "gate_list" | "worker_list" | "worker_show" | "dispatch_show" | "worker_read"
        | "crew" | "approval_scope" | "approvals" | "delegated" => false,
        "check" => p["peek"] != true && p["all"] != true,
        "ask" => p.get("resume").is_none(),
        "reset" => p.get("apply").is_some(),
        _ => true,
    }
}

/// Recovery never echoes argv, even for an unfamiliar credential spelling.
pub fn recovery(request: &str, args: &[String]) -> Value {
    let blocked = args.iter().any(|x| {
        let flag = x.split('=').next().unwrap_or_default().to_lowercase();
        flag.starts_with('-')
            && [
                "token",
                "secret",
                "password",
                "key",
                "credential",
                "auth",
                "env",
                "cookie",
                "bearer",
                "passphrase",
            ]
            .iter()
            .any(|k| flag.contains(k))
    });
    json!({"request":request,"blocked":blocked,"lookup":(!blocked).then_some("request_show")})
}

pub mod skills;
