#![deny(unsafe_code)]
use super::*;
use std::collections::BTreeSet;
#[derive(Default)]
pub struct ApprovalStream(Mutex<BTreeSet<(String, String)>>);
impl ApprovalStream {
    pub fn subscribe(&self, session: &str, id: &str) -> Result<()> {
        if id.is_empty()
            || !self
                .0
                .lock()
                .map_err(|_| NO)?
                .insert((session.into(), id.into()))
        {
            return Err(BAD);
        }
        Ok(())
    }
    pub fn frames(&self, session: &str, id: &str, entries: &[Value]) -> Result<Vec<Value>> {
        if !self
            .0
            .lock()
            .map_err(|_| NO)?
            .contains(&(session.into(), id.into()))
        {
            return Err(MISSING);
        }
        let mut frames = vec![json!({"frame":"begin","subscription":id})];
        frames.extend(
            entries
                .iter()
                .take(100)
                .map(|v| json!({"frame":"entry","value":v})),
        );
        frames.push(json!({"frame":"snapshot_complete"}));
        Ok(frames)
    }
    pub fn unsubscribe(&self, session: &str, id: &str) -> Result<Value> {
        if !self
            .0
            .lock()
            .map_err(|_| NO)?
            .remove(&(session.into(), id.into()))
        {
            return Err(MISSING);
        }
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
            if !self.manager(a) {
                return Err(NO);
            }
            let mut rows = self.approvals.iter().collect::<Vec<_>>();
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
            let v = json!({"prompt":prompt,"dispatch":d,"opened":now(),"expires":now()+600000,"session_offered":offered,"status":"pending"});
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
