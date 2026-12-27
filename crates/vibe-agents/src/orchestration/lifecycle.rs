#![deny(unsafe_code)]
use super::*;
impl Engine {
    /// Run from a host task, not the RPC reader. No database lock is held during the interval.
    pub fn coordinate(
        &self,
        a: Actor,
        params: &Value,
        cancel: &AtomicBool,
        mut emit: impl FnMut(&Value),
    ) -> Result<Value> {
        let mut p = params.clone();
        if !p.is_object() {
            return Err(BAD);
        }
        loop {
            p["request"] = json!(nonce()?);
            let stopping = cancel.load(Ordering::Acquire);
            let v = self.call(a, if stopping { "coordinator_stop" } else { "tick" }, &p)?;
            emit(&v);
            if stopping || v["status"] != "active" {
                return Ok(v);
            }
            let start = Instant::now();
            let interval = Duration::from_millis(self.policy.interval_ms.max(1));
            while !cancel.load(Ordering::Acquire) && start.elapsed() < interval {
                std::thread::sleep(
                    interval
                        .saturating_sub(start.elapsed())
                        .min(Duration::from_millis(50)),
                )
            }
        }
    }
    /// Called by the host after observing recipient state; never type into an active prompt.
    pub fn next_wake(&self, recipient: &str, state: &str) -> Result<Value> {
        let action = wake(state);
        if action != "deliver" {
            return Ok(json!({"action":action}));
        }
        let mut db = self.db.lock().map_err(|_| NO)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for mut r in runs(&tx)? {
            let mailbox = format!("run:{}", r.id);
            let coordinator = r.coordinator == recipient;
            if let Some(msg) = r.mail.iter_mut().find(|msg| {
                (msg["to"] == recipient || coordinator && msg["to"] == mailbox)
                    && msg["read"] != true
                    && msg["delivered_ms"].is_null()
            }) {
                let stamp = now();
                msg["delivered_ms"] = json!(stamp);
                let id = req(msg, "id")?.to_string();
                tx.execute(
                    "UPDATE delivery SET delivered_ms=? WHERE id=?",
                    params![stamp, id],
                )?;
                r.save(&tx)?;
                tx.commit()?;
                return Ok(json!({"action":"deliver","id":id,"run":r.id}));
            }
        }
        Ok(json!({"action":"none"}))
    }
    pub fn prune_delegations(&self) -> Result<usize> {
        let mut db = self.db.lock().map_err(|_| NO)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let all = runs(&tx)?;
        let mut count = 0;
        {
            let mut stmt =
                tx.prepare("SELECT source,target,start,end FROM delegation WHERE start<?")?;
            let old = stmt
                .query_map([now() - 2592000000], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<i64>>(3)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (source, target, start, end) in old {
                let until = (start + 86400000).min(end.unwrap_or(i64::MAX));
                if !all.iter().flat_map(|r| &r.workers).any(|w| {
                    w.manager == target && w.active() && (start..=until).contains(&w.started)
                }) {
                    count += tx.execute(
                        "DELETE FROM delegation WHERE source=? AND target=?",
                        [source, target],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(count)
    }
}
impl Run {
    pub(super) fn expire_workers(&mut self, c: &Connection, e: &Engine) -> Result<()> {
        if !e.policy.worker_auto_release {
            return Ok(());
        }
        for w in self.workers.iter_mut().filter(|w| {
            w.state == "reclaimable" && !w.working && w.deadline.is_some_and(|t| t <= now())
        }) {
            let result = e.host.stop(&w.id, &w.incarnation);
            w.state = if !result.is_empty() && result.iter().all(|v| *v) {
                "released"
            } else {
                "release_unknown"
            }
            .into();
            w.deadline = None;
            c.execute(
                "UPDATE dispatch_context SET state=? WHERE id=? AND incarnation=?",
                [&w.state, &w.id, &w.incarnation],
            )?;
        }
        Ok(())
    }
    pub(super) fn delegated_to(&self, c: &Connection, a: Actor, p: &Value) -> Result<bool> {
        let w = self.worker(req(p, "dispatch")?)?;
        Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM delegation WHERE source=? AND target=? AND ? BETWEEN start AND min(start+86400000,coalesce(end,start+86400000)))",params![a.session,w.manager,w.started],|r|r.get(0))?)
    }
}
pub fn validate_inbox(run: &str, rows: &[Value]) -> Result<()> {
    if rows.iter().all(|v| v["run"] == run) {
        Ok(())
    } else {
        Err(Error::Invalid("incompatible_peer"))
    }
}
pub fn format_mail(v: &Value) -> Result<String> {
    let sender = req(v, "from")?;
    let mut text = format!(
        "{} {}: {}\n{}",
        req(v, "type")?,
        sender,
        req(v, "subject")?,
        v["body"].as_str().unwrap_or("")
    );
    if !["item:", "background-task:", "wake:"]
        .iter()
        .any(|prefix| sender.starts_with(prefix))
    {
        text.push_str(&format!(
            "\nvibe agents orchestration reply --id {}",
            req(v, "id")?
        ))
    }
    Ok(text)
}
