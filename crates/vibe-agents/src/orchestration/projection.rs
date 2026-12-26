#![deny(unsafe_code)]
use super::*;
use std::collections::BTreeSet;
use std::collections::{BTreeMap, VecDeque};
#[derive(Default)]
struct Subscription {
    pending: VecDeque<Value>,
    watermark: u64,
    dropped: u64,
    run: String,
}
#[derive(Default)]
pub struct ApprovalStream(Mutex<BTreeMap<(String, String), Subscription>>);
impl ApprovalStream {
    pub fn subscribe(&self, session: &str, id: &str) -> Result<()> {
        self.open(session, id, "")
    }
    pub fn open(&self, session: &str, id: &str, run: &str) -> Result<()> {
        let mut all = self.0.lock().map_err(|_| NO)?;
        let key = (session.into(), id.into());
        if id.is_empty() || id.len() > 128 || all.len() >= 128 || all.contains_key(&key) {
            return Err(BAD);
        }
        all.insert(
            key,
            Subscription {
                run: run.into(),
                ..Default::default()
            },
        );
        Ok(())
    }
    pub fn publish(&self, value: &Value) -> Result<()> {
        let mut all = self.0.lock().map_err(|_| NO)?;
        for ((session, id), sub) in all.iter_mut() {
            if value["run"] != sub.run || value.get("manager").is_some_and(|v| v != session) {
                continue;
            }
            if sub.pending.len() >= 100 {
                sub.pending.pop_front();
                sub.dropped += 1;
            }
            sub.watermark += 1;
            sub.pending.push_back(
                json!({"frame":"delta","subscription":id,"watermark":sub.watermark,"value":value}),
            );
        }
        Ok(())
    }
    pub fn frames(&self, session: &str, id: &str, entries: &[Value]) -> Result<Vec<Value>> {
        self.snapshot(session, id, "", entries)
    }
    pub fn snapshot(
        &self,
        session: &str,
        id: &str,
        run: &str,
        entries: &[Value],
    ) -> Result<Vec<Value>> {
        let mut all = self.0.lock().map_err(|_| NO)?;
        let sub = all.get_mut(&(session.into(), id.into())).ok_or(MISSING)?;
        if sub.run != run {
            return Err(NO);
        }
        let mut frames = vec![json!({"frame":"begin","subscription":id,"dropped":sub.dropped})];
        sub.dropped = 0;
        frames.extend(sub.pending.drain(..));
        frames.extend(
            entries
                .iter()
                .take(100)
                .map(|v| json!({"frame":"entry","value":v})),
        );
        frames.push(json!({"frame":"snapshot_complete","watermark":sub.watermark}));
        Ok(frames)
    }
    pub fn revoke(&self, session: &str) {
        if let Ok(mut all) = self.0.lock() {
            all.retain(|(owner, _), _| owner != session);
        }
    }
    pub fn unsubscribe(&self, session: &str, id: &str) -> Result<Value> {
        self.0
            .lock()
            .map_err(|_| NO)?
            .remove(&(session.into(), id.into()))
            .ok_or(MISSING)?;
        Ok(json!({"frame":"stream_end","subscription":id}))
    }
}
pub(super) fn delegated(c: &Connection, runs: &[Run], actor: &str) -> Result<Value> {
    let mut stmt = c.prepare("SELECT target,start,end FROM delegation WHERE source=?")?;
    let mut items = vec![];
    let mut active = 0;
    for row in stmt.query_map([actor], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })? {
        let (target, start, end) = row?;
        let until = (start + 86400000).min(end.unwrap_or(i64::MAX));
        for r in runs {
            for w in &r.workers {
                if w.manager != target || w.acked || !(start..=until).contains(&w.started) {
                    continue;
                }
                if w.active() {
                    active += 1
                } else if start < now() - 2592000000
                    || w.outcome == "failed"
                        && (matches!(r.task(&w.task)?.status, Status::Done | Status::Cancelled)
                            || r.workers
                                .iter()
                                .any(|next| next.task == w.task && next.attempt > w.attempt))
                {
                    continue;
                }
                items.push(json!({"dispatch":w.id,"session":w.session,"active":w.active(),"outcome":w.outcome,"quiet":true}));
            }
        }
    }
    Ok(json!({"leads":active,"items":items}))
}
impl Run {
    pub(super) fn mailbox_manager(&self, a: Actor) -> bool {
        self.manager(a) || self.workers.iter().any(|w| w.manager == a.session)
    }
    pub(super) fn in_mailbox(&self, a: Actor, w: &Worker) -> bool {
        w.manager
            == if a.person {
                &self.coordinator
            } else {
                a.session
            }
    }
    pub(super) fn project(
        &mut self,
        c: &Connection,
        a: Actor,
        m: &str,
        p: &Value,
        policy: &Policy,
    ) -> Result<Value> {
        if m == "crew" {
            let mut managing = vec![];
            let mut managed_by = vec![];
            let mut talking_with = vec![];
            let mut known = BTreeSet::new();
            for w in self.workers.iter().rev() {
                let (party, role, section) = if w.manager == a.session {
                    (&w.session, "worker", &mut managing)
                } else if w.session == a.session {
                    (&w.manager, "manager", &mut managed_by)
                } else {
                    continue;
                };
                if !known.insert(party.clone()) {
                    continue;
                }
                let t = self.task(&w.task)?;
                let latest = self
                    .mail
                    .iter()
                    .rev()
                    .find(|v| v["from"] == *party || v["to"] == *party);
                let open = self
                    .approvals
                    .iter()
                    .filter(|v| v["dispatch"] == w.id && v["closed"].is_null())
                    .collect::<Vec<_>>();
                section.push(json!({"party":party,"role":role,"label":party,"agent":w.agent,"host":w.host,"active":w.active(),"task":self.view(t),"progress":t.note,"latest":latest,"approvals":open,"send_address":party,"open_target":w.id}));
            }
            for msg in self.mail.iter().rev() {
                let party = if msg["from"] == a.session {
                    req(msg, "to")?
                } else if msg["to"] == a.session {
                    req(msg, "from")?
                } else {
                    continue;
                };
                if known.insert(party.to_string()) {
                    talking_with.push(json!({"party":party,"role":"peer","latest":msg,"send_address":party,"open_target":party}))
                }
            }
            return Ok(
                json!({"known":true,"managed_by":managed_by,"managing":managing,"talking_with":talking_with}),
            );
        }
        if m == "handoff_end" {
            let count = c.execute(
                "UPDATE delegation SET end=? WHERE source=? AND message=? AND end IS NULL",
                params![now(), a.session, req(p, "id")?],
            )?;
            return Ok(json!({"ended":count}));
        }
        if m == "approvals" {
            if !self.mailbox_manager(a) {
                return Err(NO);
            }
            let scope = self
                .workers
                .iter()
                .filter(|w| self.in_mailbox(a, w))
                .map(|w| (w.id.as_str(), w))
                .collect::<BTreeMap<_, _>>();
            let mut rows = self
                .approvals
                .iter()
                .filter_map(|v| {
                    let worker = scope.get(v["dispatch"].as_str()?)?;
                    let mut row = v.clone();
                    row["host"] = json!(worker.host);
                    row["manager"] = json!(worker.manager);
                    if row["closed"].is_null()
                        && let Some(ended) = worker.ended
                    {
                        row["closed"] = json!(ended);
                        row["status"] = json!("ended_with_worker");
                    }
                    Some(row)
                })
                .collect::<Vec<_>>();
            rows.sort_by_key(|v| match v["closed"].as_i64() {
                Some(t) => (1, -t),
                None => (0, v["opened"].as_i64().unwrap_or_default()),
            });
            rows.truncate(100);
            return Ok(json!(rows));
        }
        let d = req(p, "dispatch")?;
        let prompt = req(p, "prompt")?;
        let w = self.worker(d)?;
        if !w.active() {
            return Err(MISSING);
        }
        let session = w.session.clone();
        let manager = w.manager.clone();
        let host = w.host.clone();
        let existing = self
            .approvals
            .iter_mut()
            .find(|v| v["dispatch"] == d && v["prompt"] == prompt);
        if m == "prompt" {
            if existing.is_some() || a.session != session {
                return Err(NO);
            }
            let scope = &p["persist"];
            let offered = scope == &json!({"scope":"session","id":"allow_for_session"});
            let v = json!({"run":self.id,"host":host,"manager":manager,"prompt":prompt,"dispatch":d,"opened":now(),"expires":now()+600000,"session_offered":offered,"status":"pending"});
            self.approvals.push(v.clone());
            return Ok(v);
        }
        if !a.person && (manager != a.session || m == "approve" && !policy.coordinator_approvals) {
            return Err(NO);
        }
        let v = existing.ok_or(MISSING)?;
        if !v["closed"].is_null() || v["expires"].as_i64().unwrap_or_default() <= now() {
            return Err(MISSING);
        }
        if p["session"] == true && (!a.person || m != "approve" || v["session_offered"] != true)
            || p.get("always").is_some()
        {
            return Err(NO);
        }
        let reason = if a.person {
            format!(
                "human decision{}",
                opt(p, "comment")?
                    .map(|s| format!(": {s}"))
                    .unwrap_or_default()
            )
        } else {
            req(p, "reason")?.into()
        };
        v["manager"] = json!(manager);
        v["host"] = json!(host);
        v["closed"] = json!(now());
        v["status"] = json!(m);
        v["reason"] = json!(reason);
        v["session"] = json!(p["session"] == true);
        let receipt = v.clone();
        let id = nonce()?;
        self.mail.push(json!({"id":id,"thread_id":id,"run":self.id,"from":a.session,"to":session,"type":"reply","subject":m,"body":reason,"prompt":prompt,"read":false}));
        Ok(receipt)
    }
}
