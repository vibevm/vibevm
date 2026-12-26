#![deny(unsafe_code)]
use super::*;
pub struct Policy {
    pub worker_boot_timeout: u64,
    pub worker_nesting_limit: u64,
    pub worker_auto_release: bool,
    pub coordinator_approvals: bool,
    pub concurrency: usize,
    pub interval_ms: u64,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            worker_boot_timeout: 600_000,
            worker_nesting_limit: 4,
            worker_auto_release: true,
            coordinator_approvals: false,
            concurrency: 4,
            interval_ms: 2000,
        }
    }
}
impl Policy {
    pub fn from_settings(v: &Value) -> Self {
        Self {
            worker_boot_timeout: v["worker_boot_timeout"]
                .as_u64()
                .filter(|n| (1..=i64::MAX as u64).contains(n))
                .unwrap_or_else(|| Self::default().worker_boot_timeout),
            worker_nesting_limit: v["worker_nesting_limit"]
                .as_u64()
                .filter(|n| (1..=64).contains(n))
                .unwrap_or(4),
            worker_auto_release: v["worker_auto_release"] != false,
            coordinator_approvals: v["coordinator_approvals"] == true,
            ..Default::default()
        }
    }
}
impl Run {
    pub(super) fn settle(
        &mut self,
        c: &Connection,
        id: &str,
        outcome: &str,
        result: Option<&str>,
        policy: &Policy,
    ) -> Result<()> {
        let w = self
            .workers
            .iter_mut()
            .find(|w| w.id == id && w.active())
            .ok_or(MISSING)?;
        let stamp = now();
        w.ended = Some(stamp);
        w.outcome = outcome.into();
        if w.state == "active" {
            w.state = "reclaimable".into();
            if policy.worker_auto_release && !w.working {
                w.deadline = Some(stamp + 60000)
            }
        }
        if c.execute(
            "UPDATE dispatch_context SET state=? WHERE id=? AND incarnation=?",
            [&w.state, &w.id, &w.incarnation],
        )? != 1
        {
            return Err(NO);
        }
        for v in &mut self.approvals {
            if v["dispatch"] == id && v["closed"].is_null() {
                v["closed"] = json!(stamp);
                v["status"] = json!("ended_with_worker")
            }
        }
        let t = self
            .tasks
            .iter_mut()
            .find(|t| t.id == w.task)
            .ok_or(MISSING)?;
        t.result = result.map(String::from);
        t.failed = outcome == "failed";
        t.status = match outcome {
            "succeeded" => Status::Done,
            "cancelled" => Status::Cancelled,
            _ => Status::InProgress,
        };
        if t.status == Status::Done {
            t.completed_ms = Some(stamp)
        }
        self.rehold();
        Ok(())
    }
    pub(super) fn start(
        &mut self,
        c: &Connection,
        a: Actor,
        p: &Value,
        e: &Engine,
        depth: u64,
    ) -> Result<Value> {
        for k in [
            "host", "worktree", "agent", "repo", "parent", "terminal", "model", "effort",
        ] {
            opt(p, k)?;
        }
        // Host owns pairing and authorization; never reinterpret an invalid target as local.
        let host = opt(p, "host")?.unwrap_or("local");
        if !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            || matches!(host, "." | "..")
        {
            return Err(BAD);
        }
        if depth >= e.policy.worker_nesting_limit {
            return Err(Error::Invalid("depth_limit"));
        }
        let task = if let Some(n) = p.get("item") {
            self.tasks
                .iter()
                .find(|t| n == &t.item)
                .ok_or(MISSING)?
                .id
                .clone()
        } else if let Some(t) = opt(p, "task")? {
            t.to_owned()
        } else {
            req(&self.create(c, p)?, "id")?.to_owned()
        };
        let t = self.task(&task)?;
        if !(t.status == Status::Scheduled || t.failed && t.status == Status::InProgress)
            || self.blocked(t).is_some()
            || self.workers.iter().any(|w| w.task == task && w.active())
        {
            return Err(Error::Invalid("not_startable"));
        }
        let id = format!("dispatch_{}", nonce()?);
        let attempt = self.workers.iter().filter(|w| w.task == task).count() + 1;
        let worktree = p["worktree"].as_str().unwrap_or("current");
        let keep = p["keep_open"]
            .as_bool()
            .unwrap_or(worktree.starts_with("new-"));
        let boot = Instant::now();
        let launch = e.host.launch(&id, &t.brief, p)?;
        // Never bind a late launch to the task, even if the host cannot interrupt startup.
        if boot.elapsed() >= Duration::from_millis(e.policy.worker_boot_timeout) {
            e.host.stop(&id, &launch.incarnation);
            return Err(Error::Invalid("worker_boot_timeout"));
        }
        let w = Worker {
            id,
            task: task.clone(),
            attempt,
            escalations: self
                .workers
                .iter()
                .rev()
                .find(|w| w.task == task && w.outcome == "failed")
                .map_or(0, |w| w.escalations),
            manager: a.session.into(),
            host: host.into(),
            agent: p["agent"].as_str().unwrap_or("default").into(),
            worktree: worktree.into(),
            session: launch.session,
            incarnation: launch.incarnation,
            depth: depth + 1,
            started: now(),
            state: if keep { "retained" } else { "active" }.into(),
            flags: launch.flags,
            ..Default::default()
        };
        c.execute(
            "INSERT INTO dispatch_context(id,run,pane,incarnation,state) VALUES(?,?,?,?,?)",
            params![w.id, self.id, w.session, w.incarnation, w.state],
        )?;
        let mut receipt = json!({"dispatch":w.id,"host":w.host,"manager":w.manager,"session":w.session,"task":task,"item":t.item,"attempt":attempt,"quiet":true,"new":true,"state":w.state});
        if let Some(flags) = &w.flags {
            receipt["saved_flags"] = json!(flags)
        }
        c.execute(
            "INSERT OR REPLACE INTO binding VALUES(?,?,?)",
            params![w.session, self.id, self.generation],
        )?;
        self.workers.push(w);
        let t = self
            .tasks
            .iter_mut()
            .find(|t| t.id == task)
            .ok_or(MISSING)?;
        t.status = Status::InProgress;
        t.failed = false;
        t.result = None;
        Ok(receipt)
    }
    pub(super) fn tick(
        &mut self,
        c: &Connection,
        m: &str,
        p: &Value,
        e: &Engine,
        depth: u64,
    ) -> Result<Value> {
        if self.tasks.is_empty() {
            return Err(Error::Invalid("empty_run"));
        }
        let manager = self.coordinator.clone();
        let a = Actor {
            session: &manager,
            person: false,
        };
        let mail = self.mail_op(c, a, "check", &json!({}), &e.policy)?;
        self.rehold();
        if m == "tick" {
            self.expire_workers(c, e)?;
            self.reconcile(c, e)?;
        }
        let active = self.workers.iter().filter(|w| w.active()).count();
        let ready = self
            .tasks
            .iter()
            .find(|t| t.status == Status::Scheduled && self.blocked(t).is_none());
        let mut dispatch = Value::Null;
        if self
            .tasks
            .iter()
            .all(|t| matches!(t.status, Status::Done | Status::Cancelled))
        {
            self.status = "done".into()
        } else if m == "coordinator_stop" {
            self.status = "failed".into()
        } else if active < e.policy.concurrency
            && let Some(t) = ready
        {
            let mut p = p.clone();
            p["item"] = json!(t.item);
            dispatch = self.start(c, a, &p, e, depth)?
        } else if active == 0 && self.tasks.iter().any(|t| t.status == Status::WaitingForYou) {
            return Ok(json!({"status":"stuck_on_gates","mail":mail}));
        }

        Ok(
            json!({"status":self.status,"dispatch":dispatch,"mail":mail,"interval_ms":e.policy.interval_ms}),
        )
    }
    pub(super) fn worker_op(
        &mut self,
        c: &Connection,
        a: Actor,
        m: &str,
        p: &Value,
        e: &Engine,
        depth: u64,
    ) -> Result<Value> {
        let manager = self.manager(a)
            || (matches!(m, "worker_stop" | "worker_ack") && self.delegated_to(c, a, p)?);
        if m == "worker_start" {
            if !manager
                && !self
                    .workers
                    .iter()
                    .any(|w| w.session == a.session && w.active())
            {
                return Err(NO);
            }
            return self.start(c, a, p, e, depth);
        }
        if m == "worker_list" {
            if !self.mailbox_manager(a) {
                return Err(NO);
            }
            let state = opt(p, "terminal_state")?;
            if state.is_some_and(|s| {
                !matches!(
                    s,
                    "active"
                        | "reclaimable"
                        | "retained"
                        | "released"
                        | "release_unknown"
                        | "release_pending"
                )
            }) {
                return Err(BAD);
            }
            return page(
                p,
                self.workers
                    .iter()
                    .filter(|w| self.in_mailbox(a, w) && state.is_none_or(|s| s == w.state))
                    .map(|w| json!(w))
                    .collect(),
                100,
            );
        }
        let w = if m == "dispatch_show" && p.get("item").is_some() {
            let t = self
                .tasks
                .iter()
                .find(|t| p["item"] == t.item)
                .ok_or(MISSING)?;
            self.workers
                .iter()
                .rev()
                .find(|w| w.task == t.id)
                .ok_or(MISSING)?
        } else {
            self.worker(req(p, "dispatch")?)?
        };
        let id = w.id.clone();
        if !manager && w.manager != a.session && w.session != a.session {
            return Err(NO);
        }
        match m {
            "dispatch_show" => {
                let brief = &self.task(&w.task)?.brief;
                let mut receipt =
                    json!({"dispatch":id,"attempt":w.attempt,"brief":brief,"context":w});
                receipt["answer_delivery_id"] = json!(store::answer_delivery(c, &id)?);
                if p["preamble"] == true {
                    receipt["preamble"] = json!(brief);
                }
                return Ok(receipt);
            }
            "worker_show" | "worker_read" => return inspect(w, m, p, e),
            _ => {}
        }
        if !manager && a.session != w.manager && m != "worker_activity" {
            return Err(NO);
        }
        let mut results = vec![];
        let mut warning = None;
        if m == "worker_release" && w.active() || w.state == "released" && m != "worker_ack" {
            return Err(BAD);
        }
        if matches!(m, "worker_stop" | "worker_release") {
            results = e.host.stop(&id, &w.incarnation);
            if results.is_empty() {
                results.push(false)
            }
        }
        if w.active() && matches!(m, "worker_stop" | "worker_abandon") {
            self.settle(
                c,
                &id,
                if m == "worker_stop" {
                    "stopped"
                } else {
                    "abandoned"
                },
                None,
                &e.policy,
            )?;
        }
        let w = self
            .workers
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(MISSING)?;
        match m {
            "worker_ack" if !w.active() => w.acked = true,
            "worker_stop" | "worker_release" => {
                w.state = if results.contains(&false) {
                    "release_unknown"
                } else {
                    "released"
                }
                .into()
            }
            "worker_abandon" => {
                w.state = "release_unknown".into();
                warning = Some("abandoned; process exit unconfirmed")
            }
            "worker_keep_open" => w.state = "retained".into(),
            "allow_auto_close" => {
                w.state = if w.active() { "active" } else { "reclaimable" }.into()
            }
            "worker_activity" => w.working = p["working"].as_bool().ok_or(BAD)?,
            _ => return Err(BAD),
        }
        w.deadline = (w.state == "reclaimable" && !w.working && e.policy.worker_auto_release)
            .then(|| now() + 60000);
        c.execute(
            "UPDATE dispatch_context SET state=? WHERE id=?",
            [&w.state, &w.id],
        )?;
        Ok(
            json!({"dispatch":id,"state":w.state,"primary":results.first(),"helpers":results.get(1..),"warning":warning,"deadline":w.deadline,"exit_code":if results.contains(&false){1}else{0}}),
        )
    }
}
fn inspect(w: &Worker, m: &str, p: &Value, e: &Engine) -> Result<Value> {
    let live = e.host.observe(&w.id);
    let obs = live.as_ref().unwrap_or(&w.observation);
    if m == "worker_read" {
        let src = opt(p, "source")?.unwrap_or("auto");
        if !matches!(src, "auto" | "terminal" | "transcript") {
            return Err(BAD);
        }
        let fallback = src == "auto" && obs["transcript"].as_array().is_none_or(Vec::is_empty);
        let source = if fallback || src == "terminal" {
            "terminal"
        } else {
            "transcript"
        };
        let mut v = page(p, obs[source].as_array().cloned().unwrap_or_default(), 100)?;
        v["source"] = json!(source);
        if fallback {
            v["fallback"] = json!(obs["fallback"].as_str().unwrap_or("transcript missing"))
        }
        return Ok(v);
    }
    let outcome = if w.active() && obs["agent_alive"] == false {
        "failed"
    } else {
        &w.outcome
    };
    let mut attention = vec![];
    if outcome == "failed" {
        attention.push("failed");
        if obs["unverifiable"] == true {
            attention.push("unverifiable")
        }
    } else if w.active() {
        if obs["human_wait"] == true {
            attention.push("waiting")
        }
        if obs["stalled"] == true {
            attention.push("stalled")
        }
    }
    Ok(
        json!({"dispatch":w.id,"host":w.host,"state":w.state,"outcome":outcome,"cached":live.is_none(),"observation":obs,"attention":attention,"next":if outcome=="failed"{"worker_start"}else{"worker_read"}}),
    )
}
