#![deny(unsafe_code)]
use super::*;
impl Engine {
    pub(crate) fn cancel_question(&self, a: Actor, id: &str) -> Result<Value> {
        let mut db = self.db.lock().map_err(|_| NO)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for mut r in runs(&tx)? {
            if let Some(i) = r
                .mail
                .iter()
                .position(|q| q["id"] == id && q["from"] == a.session && q["type"] == "question")
            {
                if r.mail[i]["status"] == "pending" {
                    r.cancel_pending(i, "connection lost");
                    r.save(&tx)?;
                }
                let result = r.mail[i].clone();
                tx.commit()?;
                return Ok(result);
            }
        }
        Err(MISSING)
    }
    pub(crate) fn reaped(&self, dispatch: &str, session: &str, token: &str) -> Result<()> {
        let mut db = self.db.lock().map_err(|_| NO)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for mut r in runs(&tx)? {
            if let Some(i) = r.workers.iter().position(|w| {
                w.id == dispatch
                    && w.session == session
                    && w.active()
                    && w.incarnation == hash(token)
            }) {
                r.disappeared(&tx, i, self, json!({"agent_alive":false}))?;
                r.save(&tx)?;
                break;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A newly opened host has no inherited process handles. Never automatically
    /// repeat a launch whose external effects cannot be verified.
    pub(super) fn reconcile(&self) -> Result<()> {
        let mut db = self.db.lock().map_err(|_| NO)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for mut run in runs(&tx)? {
            if run.workers.iter().any(Worker::active) {
                run.reconcile(&tx, self)?;
                run.save(&tx)?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn rekey(
        &self,
        dispatch: &str,
        old: &str,
        new: &str,
        incarnation: &str,
    ) -> Result<()> {
        let mut db = self.db.lock().map_err(|_| NO)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut run = runs(&tx)?
            .into_iter()
            .find(|r| r.worker(dispatch).is_ok())
            .ok_or(MISSING)?;
        let w = run
            .workers
            .iter_mut()
            .find(|w| w.id == dispatch && w.session == old && w.active())
            .ok_or(MISSING)?;
        if tx.execute("UPDATE dispatch_context SET pane=?,incarnation=? WHERE id=? AND pane=? AND incarnation=?",params![new,incarnation,dispatch,old,w.incarnation])?!=1{return Err(NO)}
        w.session = new.into();
        w.incarnation = incarnation.into();
        run.redirect(&tx, old, new)?;
        tx.execute(
            "UPDATE binding SET actor=? WHERE actor=? AND run=?",
            [new, old, &run.id],
        )?;
        run.save(&tx)?;
        tx.commit()?;
        Ok(())
    }
}
impl Run {
    pub(super) fn cancel_pending(&mut self, i: usize, reason: &str) {
        let q = &mut self.mail[i];
        q["status"] = json!("cancelled");
        q["reason"] = json!(reason);
        q["read"] = json!(true);
        let gate = q["gate"].clone();
        if gate.is_string() {
            self.gates
                .retain(|g| g["id"] != gate || !g["resolution"].is_null());
            self.rehold();
        }
    }

    pub(super) fn reconcile(&mut self, c: &Connection, e: &Engine) -> Result<()> {
        for i in 0..self.workers.len() {
            if !self.workers[i].active() {
                continue;
            }
            let id = self.workers[i].id.clone();
            let obs = e.host.observe(&id).unwrap_or(Value::Null);
            if obs["agent_alive"] != true {
                self.disappeared(c, i, e, obs)?;
            } else {
                self.workers[i].observation = obs;
            }
        }
        Ok(())
    }
    fn disappeared(&mut self, c: &Connection, i: usize, e: &Engine, mut obs: Value) -> Result<()> {
        let w = &mut self.workers[i];
        let id = w.id.clone();
        let missing = obs["agent_alive"].is_null();
        if !obs.is_object() {
            obs = json!({});
        }
        w.escalations = w.escalations.saturating_add(1);
        let tripped = w.escalations >= 3;
        obs["unverifiable"] = json!(missing);
        obs["attention"] = json!(if tripped {
            "circuit_breaker"
        } else if missing {
            "unverifiable"
        } else {
            "unexpected_exit"
        });
        obs["next"] = json!("worker_start");
        w.observation = obs;
        self.settle(
            c,
            &id,
            "failed",
            Some(if tripped {
                "circuit breaker"
            } else if missing {
                "worker process unverifiable"
            } else {
                "unexpected exit"
            }),
            &e.policy,
        )
    }
    fn redirect(&mut self, c: &Connection, old: &str, new: &str) -> Result<()> {
        for helper in &mut self.workers {
            if helper.manager == old {
                helper.manager = new.into();
            }
        }
        for msg in &mut self.mail {
            if msg["to"] == old && msg["read"] != true {
                msg["to"] = json!(new);
                msg["delivered_ms"] = Value::Null;
                c.execute(
                    "UPDATE delivery SET recipient=?,delivered_ms=NULL WHERE id=?",
                    [new, req(msg, "id")?],
                )?;
            }
        }
        Ok(())
    }
    pub(super) fn send(
        &mut self,
        c: &Connection,
        a: Actor,
        p: &Value,
        e: &Engine,
    ) -> Result<Value> {
        let Some(to) = p["to"].as_str() else {
            return self.mail_op(c, a, "send", p, &e.policy);
        };
        let Some(w) = self
            .workers
            .iter()
            .rev()
            .find(|w| to == w.session || to.strip_prefix("dispatch:") == Some(&w.id))
        else {
            return self.mail_op(c, a, "send", p, &e.policy);
        };
        if !self.manager(a) && w.manager != a.session {
            return self.mail_op(c, a, "send", p, &e.policy);
        }
        if to.starts_with("dispatch:") && p.get("item").is_some() {
            return self.mail_op(c, a, "send", p, &e.policy);
        }
        if p.get("item").is_some()
            || p.get("dispatch").is_some_and(|d| d != &w.id)
            || p.get("task").is_some_and(|t| t != &w.task)
        {
            return Err(BAD);
        }
        let old = w.session.clone();
        let dispatch = w.id.clone();
        let task = w.task.clone();
        let active = w.active();
        let depth = w.depth.saturating_sub(1);
        let launch = json!({"previous_dispatch":dispatch,"task":task,"agent":w.agent,"worktree":w.worktree,"host":w.host,"cwd":p["cwd"]});
        let mut arg = p.clone();
        arg.as_object_mut().ok_or(BAD)?.remove("dispatch");
        let mut msg = self.mail_op(c, a, "send", &arg, &e.policy)?;
        msg["dispatch"] = json!(dispatch);
        msg["task"] = json!(task);
        if !active {
            let bound: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM binding WHERE actor=? AND run=? AND generation=?)",
                params![self.coordinator, self.id, self.generation],
                |r| r.get(0),
            )?;
            if !bound || self.workers.iter().any(|w| w.task == task && w.active()) {
                msg["escalation"] = json!(if !bound {
                    "coordinator_unbound"
                } else {
                    "dispatch_superseded"
                });
            } else {
                let t = self
                    .tasks
                    .iter_mut()
                    .find(|t| t.id == task)
                    .ok_or(MISSING)?;
                t.status = Status::Scheduled;
                t.completed_ms = None;
                let receipt = self.start(c, a, &launch, e, depth)?;
                self.status = "active".into();
                let new = req(&receipt, "session")?;
                self.redirect(c, &old, new)?;
                msg["to"] = json!(new);
                msg["dispatch"] = receipt["dispatch"].clone();
                msg["follow_up"] = receipt;
            }
        }
        *self.mail.last_mut().ok_or(MISSING)? = msg.clone();
        Ok(msg)
    }
}
