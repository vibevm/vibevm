#![deny(unsafe_code)]
use super::*;
use Status::*;
impl Engine {
    pub(super) fn perform(
        &self,
        c: &Connection,
        a: Actor,
        m: &str,
        p: &Value,
        write: bool,
    ) -> Result<Value> {
        let mut all = runs(c)?;
        let current = c
            .query_row("SELECT run FROM binding WHERE actor=?", [a.session], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        match m {
            "run_create" => {
                let r = Run {
                    id: format!("run_{}", nonce()?),
                    objective: req(p, "objective")?.into(),
                    coordinator: a.session.into(),
                    generation: 1,
                    status: "active".into(),
                    ..Default::default()
                };
                r.save(c)?;
                bind(c, a.session, &r)?;
                return Ok(r.summary());
            }
            "run_current" => {
                return Ok(all
                    .iter()
                    .find(|r| Some(&r.id) == current.as_ref() && r.coordinator == a.session)
                    .map(Run::summary)
                    .unwrap_or_default());
            }
            "run_list" => {
                let full = p["full"] == true;
                return page(
                    p,
                    all.iter()
                        .map(|r| {
                            let mut v = r.summary();
                            if !full {
                                v["objective"] =
                                    json!(r.objective.chars().take(80).collect::<String>())
                            }
                            v
                        })
                        .collect(),
                    if full { 100 } else { 10 },
                );
            }
            "handover" => {
                let next = req(p, "successor")?;
                if next == a.session {
                    return Err(BAD);
                }
                let mut ids = vec![];
                for r in all
                    .iter_mut()
                    .filter(|r| r.coordinator == a.session && r.status == "active")
                {
                    r.rebind(c, next)?;
                    ids.push(&r.id)
                }
                return Ok(json!({"runs":ids}));
            }
            "delegated" => return projection::delegated(c, &all, a.session),
            "task_list" if p["all"] == true && a.person => {
                return Ok(json!(
                    all.iter()
                        .flat_map(|r| r.tasks.iter().map(|t| r.view(t)))
                        .collect::<Vec<_>>()
                ));
            }
            _ => {}
        }
        let named = opt(p, "to")?.and_then(|s| s.strip_prefix("run:"));
        let explicit = opt(p, "run")?;
        if named.is_some_and(|s| s.trim().is_empty() || explicit.is_some_and(|e| s != e)) {
            return Err(BAD);
        }
        let dispatch = opt(p, "dispatch")?
            .or_else(|| p["payload"]["dispatch"].as_str())
            .or_else(|| p["to"].as_str()?.strip_prefix("dispatch:"));
        let inferred = all
            .iter()
            .find(|r| {
                r.workers.iter().any(|w| Some(w.id.as_str()) == dispatch)
                    || r.mail
                        .iter()
                        .any(|v| v["id"] == p["resume"] || v["id"] == p["id"])
                    || r.tasks
                        .iter()
                        .any(|t| p["id"] == t.id || p["item"] == t.item)
                    || r.gates.iter().any(|v| v["id"] == p["id"])
            })
            .map(|r| r.id.as_str());
        let id = explicit
            .or(named)
            .or(inferred)
            .or(current.as_deref())
            .ok_or(MISSING)?
            .to_owned();
        let depth = all
            .iter()
            .flat_map(|r| &r.workers)
            .filter(|w| w.session == a.session && w.active())
            .map(|w| w.depth)
            .max()
            .unwrap_or(0);
        let r = all.iter_mut().find(|r| r.id == id).ok_or(MISSING)?;
        let manager = r.manager(a);
        let v = match m {
            "run_use" if a.person || manager => {
                r.rebind(c, a.session)?;
                r.summary()
            }
            "run_show" => {
                let mut v = r.summary();
                if p["removed"] == true || p.get("cursor").is_some() {
                    if !manager {
                        return Err(NO);
                    }
                    v["removed"] = page(p, r.removed.clone(), 10)?
                }
                v
            }
            "reset" if manager => r.reset(c, p)?,
            "task_create" if manager => r.create(c, p)?,
            "task_list" => json!(r.tasks.iter().map(|t| r.view(t)).collect::<Vec<_>>()),
            "task_update" => r.update(c, a, p, &self.policy)?,
            "gate_list" => json!(r.gates),
            "gate_create" if manager => r.gate(p)?,
            "gate_resolve" if manager => r.resolve(p)?,
            "send" => r.send(c, a, p, self)?,
            "reply" | "inbox" | "check" | "ask" => r.mail_op(c, a, m, p, &self.policy)?,
            "approval_scope" if r.mailbox_manager(a) => json!(r.id),
            "crew" | "approvals" | "approve" | "deny" | "prompt" | "handoff_end" => {
                r.project(c, a, m, p, &self.policy)?
            }
            "tick" | "coordinator_stop" if manager => r.tick(c, m, p, self, depth)?,
            "dispatch_show" | "worker_start" | "worker_ack" | "worker_release"
            | "worker_keep_open" | "allow_auto_close" | "worker_list" | "worker_stop"
            | "worker_abandon" | "worker_show" | "worker_read" | "worker_activity" => {
                r.worker_op(c, a, m, p, self, depth)?
            }
            _ => return Err(NO),
        };
        if write && v["consent_required"] != true {
            r.save(c)?
        }
        Ok(v)
    }
}
fn bind(c: &Connection, actor: &str, r: &Run) -> Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO binding VALUES(?,?,?)",
        params![actor, r.id, r.generation],
    )?;
    Ok(())
}
impl Run {
    fn rebind(&mut self, c: &Connection, next: &str) -> Result<()> {
        c.execute("DELETE FROM binding WHERE run=?", [&self.id])?;
        for w in &mut self.workers {
            if w.manager == self.coordinator {
                w.manager = next.into()
            }
        }
        for v in &mut self.mail {
            if v["read"] != true
                && (v["to"] == self.coordinator || v["to"] == format!("run:{}", self.id))
            {
                if v["to"] == self.coordinator {
                    v["to"] = json!(next)
                }
                v["delivered_ms"] = Value::Null;
                c.execute(
                    "UPDATE delivery SET delivered_ms=NULL,recipient=? WHERE id=?",
                    [next, req(v, "id")?],
                )?;
            }
        }
        self.coordinator = next.into();
        self.generation += 1;
        bind(c, next, self)?;
        self.save(c)
    }
    fn reset(&mut self, c: &Connection, p: &Value) -> Result<Value> {
        let scopes: Vec<_> = ["all", "tasks", "messages"]
            .into_iter()
            .filter(|s| p[*s] == true)
            .collect();
        if scopes.len() != 1 || p.get("yes").is_some() {
            return Err(BAD);
        }
        let scope = scopes[0];
        let digest = hash(serde_json::to_vec(&(scope, &self))?);
        if p["apply"] != digest {
            return Ok(
                json!({"scope":scope,"run":self.id,"tasks":self.tasks.len(),"messages":self.mail.len(),"plan_hash":digest,"apply_hint":format!("--apply {digest}"),"consent_required":true,"exit_code":8}),
            );
        }
        if scope != "messages" {
            if self
                .workers
                .iter()
                .any(|w| w.active() || w.state != "released")
            {
                return Err(Error::Invalid("worker_owned"));
            }
            self.removed.extend(self.tasks.drain(..).map(|t| json!(t)));
            self.workers.clear();
            self.approvals.clear();
            self.gates.clear()
        }
        if scope != "tasks" {
            for msg in self.mail.drain(..) {
                c.execute("DELETE FROM delivery WHERE id=?", [req(&msg, "id")?])?;
                self.removed.push(msg)
            }
        }
        Ok(json!({"reset":scope}))
    }
    pub(super) fn blocked(&self, t: &Task) -> Option<i64> {
        t.dependencies
            .iter()
            .filter_map(|s| self.task(s).ok())
            .find(|t| t.status != Done)
            .map(|t| t.item)
    }
    fn failed_dispatch(&self, t: &Task) -> Option<&str> {
        if !t.failed || t.status != InProgress {
            return None;
        }
        self.workers
            .iter()
            .rev()
            .find(|w| w.task == t.id)
            .filter(|w| !w.active() && w.outcome == "failed")
            .map(|w| w.id.as_str())
    }
    pub(super) fn view(&self, t: &Task) -> Value {
        let mut v = json!(t);
        if let Some(dispatch) = self.failed_dispatch(t) {
            v["failed_dispatch"] = json!(dispatch);
        }
        let dep = self.blocked(t);
        v["run"] = json!(self.id);
        v["suffix_ru"] = match t.status {
            Scheduled => json!(dep.map(|d| format!("ждёт №{d}"))),
            InProgress if t.failed => json!("попытка не удалась"),
            _ => Value::Null,
        };
        v["ready"] = json!(t.status == Scheduled && dep.is_none());
        v["suffix"] = match t.status {
            Scheduled => json!(dep.map(|d| format!("waiting on #{d}"))),
            InProgress if t.failed => json!("attempt failed"),
            _ => Value::Null,
        };
        v
    }
    pub(super) fn create(&mut self, c: &Connection, p: &Value) -> Result<Value> {
        let dependencies: Vec<String> = match p.get("dependencies") {
            Some(v) => serde_json::from_value(v.clone()).map_err(|_| BAD)?,
            None => vec![],
        };
        let parent = opt(p, "parent")?.map(String::from);
        // New IDs are server-issued; edges can only point backward, never form a cycle.
        for id in dependencies.iter().chain(&parent) {
            self.task(id)?;
        }
        c.execute("INSERT INTO sequence DEFAULT VALUES", [])?;
        let item = c.last_insert_rowid();
        let brief = opt(p, "brief")?.or(opt(p, "spec")?).ok_or(BAD)?;
        let t = Task {
            id: format!("task_{item}"),
            item,
            title: opt(p, "title")?.unwrap_or(brief).into(),
            brief: brief.into(),
            dependencies,
            parent,
            ..Default::default()
        };
        let v = self.view(&t);
        self.tasks.push(t);
        Ok(v)
    }
    fn update(&mut self, c: &Connection, a: Actor, p: &Value, policy: &Policy) -> Result<Value> {
        let id = req(p, "id")?;
        let t = self.task(id)?;
        let note = opt(p, "note")?;
        let result = opt(p, "result")?;
        let active = self.workers.iter().find(|w| w.task == id && w.active());
        // An Inbox decision must still name the latest settled failure under the write lock.
        if let Some(dispatch) = opt(p, "failed_dispatch")? {
            if !a.person
                || self.failed_dispatch(t) != Some(dispatch)
                || active.is_some()
                || !matches!(p["status"].as_str(), Some("planned" | "cancelled"))
            {
                return Err(NO);
            }
        }
        if p.get("dependencies").is_some() || p.get("parent").is_some() {
            return Err(BAD);
        }
        if let Some(note) = note {
            if result.is_some() || p.get("status").is_some() {
                return Err(BAD);
            }
            if !self.manager(a) && !active.is_some_and(|w| w.session == a.session) {
                return Err(NO);
            }
            self.tasks
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or(MISSING)?
                .note = Some(note.into());
        } else {
            if !self.manager(a) {
                return Err(NO);
            }
            let status: Status = serde_json::from_value(p["status"].clone()).map_err(|_| BAD)?;
            if matches!(t.status, Done | Cancelled | WaitingForYou)
                || status == WaitingForYou
                || (status != Cancelled && self.blocked(t).is_some())
                || (status == Scheduled && active.is_some())
            {
                return Err(BAD);
            }
            if let Some(w) = active {
                if matches!(status, Done | Cancelled) {
                    self.settle(
                        c,
                        &w.id.clone(),
                        if status == Done {
                            "succeeded"
                        } else {
                            "cancelled"
                        },
                        result,
                        policy,
                    )?;
                }
            }
            let t = self.tasks.iter_mut().find(|t| t.id == id).ok_or(MISSING)?;
            t.status = status;
            t.failed = false;
            t.result = result.map(String::from);
            t.completed_ms = matches!(status, Done | Cancelled).then(now);
        }
        Ok(self.view(self.task(id)?))
    }
    pub(super) fn gate(&mut self, p: &Value) -> Result<Value> {
        let task = req(p, "task")?;
        self.task(task)?;
        let mut warn = false;
        let options = match p.get("options") {
            None => vec![],
            Some(Value::String(s)) => s.split(',').map(|s| s.trim().to_owned()).collect(),
            Some(Value::Array(v)) => v
                .iter()
                .map(|v| {
                    v.as_str().map(String::from).unwrap_or_else(|| {
                        warn = true;
                        v.to_string()
                    })
                })
                .collect(),
            _ => return Err(BAD),
        };
        let g = json!({"id":nonce()?,"question":req(p,"question")?,"task":task,"options":options,"coerced":warn});
        if warn {
            warning("decision_gate_options_coerced");
        }
        self.gates.push(g.clone());
        self.rehold();
        Ok(g)
    }
    pub(super) fn rehold(&mut self) {
        for t in &mut self.tasks {
            if matches!(t.status, Done | Cancelled) {
                continue;
            }
            if self
                .gates
                .iter()
                .any(|g| g["task"] == t.id && g["resolution"].is_null())
            {
                t.status = WaitingForYou
            } else if t.status == WaitingForYou {
                t.status = if self.workers.iter().any(|w| w.task == t.id && w.active()) {
                    InProgress
                } else {
                    Scheduled
                }
            }
        }
    }
    pub(super) fn resolve(&mut self, p: &Value) -> Result<Value> {
        let id = req(p, "id")?;
        let answer = req(p, "resolution")?;
        let g = self
            .gates
            .iter_mut()
            .find(|g| g["id"] == id)
            .ok_or(MISSING)?;
        if !g["resolution"].is_null() {
            return if g["resolution"] == answer {
                Ok(g.clone())
            } else {
                Err(Error::Invalid("answer_conflict"))
            };
        }
        g["resolution"] = json!(answer);
        let v = g.clone();
        self.rehold();
        Ok(v)
    }
}
