#![deny(unsafe_code)]
use super::journal::*;
use crate::launch_seam::{LaunchSpec, ProcessExecutor, ProcessHandle};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Terminal,
    Chat,
}
impl Kind {
    pub fn label(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::Chat, true) => "беседой",
            (Self::Chat, false) => "in chat",
            (Self::Terminal, true) => "в терминале",
            _ => "in terminal",
        }
    }
    pub fn toggle(self, readable: bool, ru: bool) -> Option<&'static str> {
        match self {
            Self::Terminal => readable.then_some(if ru { "Беседа" } else { "Chat" }),
            Self::Chat => Some(if ru {
                "Продолжить в терминале"
            } else {
                "Continue in terminal"
            }),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub provider: String,
    pub handles: Vec<String>,
    pub workspace: String,
    pub host: String,
    pub kind: Kind,
    pub staged: Option<String>,
}
impl Session {
    pub fn admit(&self, decline: Option<&str>, ru: bool) -> Result<()> {
        if self.kind == Kind::Chat
            && let Some(reason) = decline
        {
            return Err(Error::ChatDeclined(if ru {
                format!(
                    "{} не запускается беседой: {reason} · Запустить в терминале",
                    self.provider
                )
            } else {
                format!(
                    "{} cannot start in chat: {reason} · Start in terminal",
                    self.provider
                )
            }));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Lease {
    pub id: String,
    pub caller: String,
    pub fence: i64,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Decision {
    Accepted(i64),
    DeniedTarget,
    InvalidPayload,
    NotPending,
}
#[derive(Debug)]
pub struct Receipt {
    pub replayed: bool,
    pub result: Decision,
}
pub struct Command<'a> {
    pub lease: &'a Lease,
    pub op: &'a str,
    pub timestamp_ms: i64,
    pub event: Event,
}
fn record(tx: &Connection, id: &str) -> Result<(Session, i64, Option<String>)> {
    let (raw, fence, owner): (Vec<u8>, _, _) = tx
        .query_row(
            "SELECT CAST(record AS BLOB),fence,writer FROM sessions WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or(Error::NotAttached)?;
    Ok((
        serde_json::from_slice(&raw).map_err(|_| Error::Unreadable)?,
        fence,
        owner,
    ))
}
impl Journal {
    // Only the profile writer holding the exclusive sidecar may recover its leases.
    pub(crate) fn recover_writer(&self, caller: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE sessions SET writer=NULL,fence=fence+1 WHERE writer=?",
                [caller],
            )?;
            Ok(())
        })
    }
    pub fn create(
        &self,
        s: &Session,
        caller: &str,
        decline: Option<&str>,
        ru: bool,
    ) -> Result<Lease> {
        s.admit(decline, ru)?;
        if [caller, &s.provider, &s.host, &s.workspace]
            .iter()
            .any(|v| v.trim().is_empty())
        {
            return Err(Error::Invalid);
        }
        self.write(|tx| {
            let id: String = tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO sessions(id,record,fence,writer) VALUES(?,?,1,?)",
                params![id, encode(s)?, caller],
            )?;
            Ok(Lease {
                id,
                caller: caller.into(),
                fence: 1,
            })
        })
    }
    pub fn launch(
        &self,
        s: &Session,
        caller: &str,
        decline: Option<&str>,
        ru: bool,
        exec: &dyn ProcessExecutor,
        mut spec: LaunchSpec,
    ) -> Result<(Lease, Box<dyn ProcessHandle>)> {
        if s.kind == Kind::Chat && matches!(s.provider.as_str(), "claude" | "codex") {
            crate::chat::preferences::Chat::for_workspace(&spec.cwd)
                .launch_args(&s.provider, &mut spec.args);
        }
        if spec.host_target.0 == "local"
            && let Some(dir) = super::history::host_dir()
        {
            let path = dir.join("settings.toml");
            if s.provider == "claude" {
                crate::orchestration::skills::attach(
                    &path,
                    &dir.join("builtin-skills"),
                    &mut spec.args,
                )?;
            }
            if s.kind == Kind::Terminal {
                crate::launch_seam::terminal::TerminalPlan::read(&path, std::env::consts::OS)
                    .map_err(|_| Error::Invalid)?
                    .apply(&mut spec);
            }
        }
        let lease = self.create(s, caller, decline, ru)?;
        match exec.spawn(spec) {
            Ok(child) => Ok((lease, child)),
            Err(_) => {
                self.write(|tx| {
                    tx.execute(
                        "DELETE FROM sessions WHERE id=? AND fence=1 AND writer=?",
                        params![lease.id, caller],
                    )?;
                    Ok(())
                })?;
                Err(Error::Processless)
            }
        }
    }
    pub fn inspect(&self, id: &str) -> Result<Session> {
        let db = self.db.lock().map_err(|_| Error::Unavailable)?;
        Ok(record(&db, id)?.0)
    }
    pub fn release(&self, l: &Lease) -> Result<()> {
        self.write(|tx| {
            if tx.execute(
                "UPDATE sessions SET writer=NULL,fence=fence+1 WHERE id=? AND writer=? AND fence=?",
                params![l.id, l.caller, l.fence],
            )? != 1
            {
                return Err(Error::Stale);
            }
            Ok(())
        })
    }
    pub fn attach(&self, id: &str, caller: &str) -> Result<Lease> {
        if caller.trim().is_empty() {
            return Err(Error::Invalid);
        }
        self.write(|tx| {
            let (_, f, owner) = record(tx, id)?;
            if owner.is_some() {
                return Err(Error::Stale);
            }
            tx.execute(
                "UPDATE sessions SET writer=?,fence=fence+1 WHERE id=?",
                params![caller, id],
            )?;
            Ok(Lease {
                id: id.into(),
                caller: caller.into(),
                fence: f + 1,
            })
        })
    }
    pub fn apply(
        &self,
        c: Command<'_>,
        withdrawn: &AtomicBool,
        allow: impl FnOnce(&str) -> bool,
    ) -> Result<Receipt> {
        self.apply_measured(c, withdrawn, allow, None)
    }
    pub(crate) fn apply_measured(
        &self,
        c: Command<'_>,
        withdrawn: &AtomicBool,
        allow: impl FnOnce(&str) -> bool,
        metrics: Option<super::history::Metrics>,
    ) -> Result<Receipt> {
        if c.op.trim().is_empty() || !(1..=253402300799999).contains(&c.timestamp_ms) {
            return Err(Error::Invalid);
        }
        let l = c.lease;
        let id = &l.id;
        let payload = match &metrics {
            Some(m) => encode(&(&l.caller, c.timestamp_ms, &c.event, m))?,
            None => encode(&(&l.caller, c.timestamp_ms, &c.event))?,
        };
        let hash = Sha256::digest(payload).to_vec();
        self.write(|tx| {
            let (mut session, fence, owner) = record(tx, id)?;
            let saved = tx
                .query_row(
                    "SELECT hash,result FROM receipts WHERE session=? AND op=?",
                    params![id, c.op],
                    |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)),
                )
                .optional()?;
            if let Some((old, result)) = saved {
                if old != hash {
                    return Err(Error::Conflict);
                }
                return Ok(Receipt {
                    replayed: true,
                    result: serde_json::from_slice(&result).map_err(|_| Error::Unreadable)?,
                });
            }
            if withdrawn.load(Ordering::Acquire) {
                return Err(Error::Withdrawn);
            }
            if fence != l.fence || owner.as_ref() != Some(&l.caller) {
                return Err(Error::Stale);
            }
            let page = replay(tx, id, 0, usize::MAX)?;
            if page.truncated {
                return Err(Error::Unreadable);
            }
            let mut event = c.event;
            let seq = page.boundary + 1;
            let mut result = Decision::Accepted(seq);
            if event.validate().is_err() {
                result = Decision::InvalidPayload
            } else {
                match &mut event {
                    Event::Send { target, .. } => {
                        let effective = target.get_or_insert_with(|| {
                            session
                                .staged
                                .clone()
                                .unwrap_or_else(|| session.provider.clone())
                        });
                        if !allow(effective) {
                            result = Decision::DeniedTarget
                        }
                    }
                    Event::Stage(target) => {
                        session.staged = target.clone();
                        tx.execute(
                            "UPDATE sessions SET record=? WHERE id=?",
                            params![encode(&session)?, id],
                        )?;
                    }
                    Event::Answer { request, choice } => {
                        let choices = match page.events.get(request.saturating_sub(1) as usize) {
                            Some(Event::Approval { options, .. }) if options.is_empty() => 3,
                            Some(Event::Approval { options, .. }) => options.len(),
                            _ => 0,
                        };
                        let answered = page
                            .events
                            .iter()
                            .any(|e| matches!(e,Event::Answer{request:n,..} if n==request));
                        if answered || usize::from(*choice) > choices {
                            result = Decision::NotPending
                        }
                    }
                    _ => {}
                }
            }
            if matches!(result, Decision::Accepted(_)) {
                let raw = encode(&event)?;
                tx.execute("INSERT INTO events VALUES(?,?,?)", params![id, seq, raw])?;
                if let Some(m) = metrics {
                    tx.execute(
                        "INSERT INTO metrics VALUES(?,?,?,?)",
                        params![id, seq, c.timestamp_ms, encode(&m)?],
                    )?;
                }
                if matches!(event, Event::Send { .. } | Event::Answer { .. }) {
                    tx.execute("INSERT INTO queue VALUES(?,?,?)", params![id, seq, raw])?;
                }
                tx.execute("DELETE FROM outlines WHERE session=?", [id])?;
            }
            tx.execute(
                "INSERT INTO receipts VALUES(?,?,?,?)",
                params![id, c.op, hash, encode(&result)?],
            )?;
            if withdrawn.load(Ordering::Acquire) {
                return Err(Error::Withdrawn);
            }
            Ok(Receipt {
                result,
                replayed: false,
            })
        })
    }
}
pub fn approval_labels(options: &[String], ru: bool) -> String {
    if options.is_empty() {
        return if ru {
            "1 Да · 2 Всегда · 3 Нет"
        } else {
            "1 Yes · 2 Always · 3 No"
        }
        .into();
    }
    options
        .iter()
        .take(64)
        .enumerate()
        .map(|(i, s)| format!("{} {s}", i + 1))
        .collect::<Vec<_>>()
        .join(" · ")
}
