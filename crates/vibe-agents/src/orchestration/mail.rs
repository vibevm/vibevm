#![deny(unsafe_code)]
use super::*;
pub const MAIL_TYPES: &[&str] = &[
    "status",
    "dispatch",
    "worker_done",
    "merge_ready",
    "escalation",
    "handoff",
    "decision_gate",
    "question",
    "heartbeat",
    "reply",
];
pub fn wake(state: &str) -> &'static str {
    match state {
        "idle" | "done" => "deliver",
        "working" => "queue",
        _ => "hold",
    }
}
pub fn retry_completion<T, E>(
    key: &str,
    mut send: impl FnMut(&str) -> std::result::Result<T, E>,
    transient: impl Fn(&E) -> bool,
) -> std::result::Result<T, E> {
    let start = Instant::now();
    let budget = Duration::from_secs(120);
    loop {
        match send(key) {
            Err(e) if transient(&e) => {
                std::thread::sleep(Duration::from_millis(100));
                if start.elapsed() >= budget {
                    return Err(e);
                }
            }
            other => return other,
        }
    }
}
impl Run {
    pub(super) fn mail_op(
        &mut self,
        c: &Connection,
        a: Actor,
        m: &str,
        p: &Value,
        policy: &Policy,
    ) -> Result<Value> {
        let mailbox = format!("run:{}", self.id);
        let manager = self.manager(a);
        for k in [
            "to",
            "chat",
            "host",
            "thread_id",
            "for",
            "task",
            "dispatch",
            "from",
        ] {
            opt(p, k)?;
        }
        if matches!(m, "check" | "inbox") {
            if ["peek", "all", "unread"]
                .iter()
                .filter(|k| p[**k] == true)
                .count()
                > 1
            {
                return Err(BAD);
            }
            let types = opt(p, "types")?
                .map(|s| s.split(',').collect::<Vec<_>>())
                .unwrap_or_default();
            if types.iter().any(|k| !MAIL_TYPES.contains(k)) {
                return Err(Error::Invalid(
                    "invalid types: expected status, dispatch, worker_done, merge_ready, escalation, handoff, decision_gate, question, heartbeat, reply",
                ));
            }
            let target = opt(p, "terminal")?;
            let mut rows = vec![];
            for v in &self.mail {
                if !(v["to"] == a.session
                    || (manager && v["to"] == mailbox)
                    || (m == "inbox" && manager))
                    || target.is_some_and(|s| v["to"] != s)
                    || (!types.is_empty() && !types.contains(&req(v, "type")?))
                    || (m == "check" && p["all"] != true && v["read"] == true)
                {
                    continue;
                }
                rows.push(v.clone())
            }
            let result = page(p, rows, 100)?;
            if m == "check" && p["peek"] != true && p["all"] != true {
                for v in &mut self.mail {
                    if result["items"]
                        .as_array()
                        .is_some_and(|l| l.iter().any(|row| row["id"] == v["id"]))
                    {
                        v["read"] = json!(true)
                    }
                }
            }
            return Ok(result);
        }
        if m == "ask" {
            if let Some(id) = opt(p, "resume")? {
                if p.get("question").is_some() || p.get("options").is_some() {
                    return Err(BAD);
                }
                let i = self
                    .mail
                    .iter()
                    .position(|v| {
                        v["id"] == id && v["from"] == a.session && v["type"] == "question"
                    })
                    .ok_or(MISSING)?;
                let q = &self.mail[i];
                if q["status"] == "pending"
                    && q["dispatch"]
                        .as_str()
                        .is_some_and(|d| !self.worker(d).is_ok_and(Worker::active))
                {
                    self.cancel_pending(i, "dispatch inactive");
                    self.save(c)?;
                }
                return Ok(self.mail[i].clone());
            }
            req(p, "question")?;
        }
        let kind = match m {
            "ask" => "question",
            "reply" => "reply",
            _ => req(p, "type")?,
        };
        if !MAIL_TYPES.contains(&kind)
            || (kind == "reply" && m != "reply")
            || (kind != "worker_done" && p.get("outcome").is_some())
        {
            return Err(BAD);
        }
        let priority = opt(p, "priority")?.unwrap_or("normal");
        if !matches!(priority, "normal" | "high" | "urgent") {
            return Err(BAD);
        }
        let id = format!("msg_{}", nonce()?);
        let mut thread = opt(p, "thread_id")?.unwrap_or(&id).to_owned();
        let mut to = opt(p, "to")?.unwrap_or(&mailbox).to_owned();
        let subject = match m {
            "ask" => req(p, "question")?,
            "reply" => "reply",
            _ => req(p, "subject")?,
        };
        let body = if matches!(kind, "worker_done" | "reply") {
            req(p, "body")?
        } else {
            p["body"].as_str().unwrap_or("")
        };
        let mut gate = Value::Null;
        if m == "reply" {
            let original = req(p, "id")?;
            let msg = self
                .mail
                .iter_mut()
                .find(|v| v["id"] == original)
                .ok_or(MISSING)?;
            let authorized = if msg["to"] == "human" {
                a.person && msg["type"] == "question"
            } else {
                msg["to"] == a.session || (manager && msg["to"] == mailbox)
            };
            if !authorized {
                return Err(NO);
            }
            thread = req(msg, "thread_id")?.into();
            to = req(msg, "from")?.into();
            if msg["type"] == "question" {
                if msg["status"] != "pending" {
                    return Err(Error::Invalid("answer_conflict"));
                }
                msg["status"] = json!("answered");
                msg["answer"] = json!(body);
                let g = msg["gate"].clone();
                if g.is_string() {
                    self.resolve(&json!({"id":g,"resolution":body}))?;
                }
            }
        }
        if let Some(d) = to.strip_prefix("dispatch:") {
            let w = self.worker(d)?;
            if let Some(item) = p.get("item") {
                let item = item.as_i64().filter(|n| *n > 0).ok_or(BAD)?;
                if !manager && w.manager != a.session {
                    return Err(NO);
                }
                let brief = self
                    .tasks
                    .iter()
                    .find(|t| t.item == item)
                    .map_or(subject, |t| t.brief.as_str());
                let prefix = if w.active() {
                    "Worker running: wait for its report, omit --item to message it now, or start"
                } else {
                    "Worker settled: start"
                };
                return Err(Error::DispatchGuidance(format!(
                    "{prefix} a new worker without --terminal: vibe agents orchestration worker-start --item {item} --worktree {} --agent {} --spec {}",
                    argument(&w.worktree),
                    argument(&w.agent),
                    argument(brief)
                )));
            }
            to = w.session.clone();
        }
        let mut coerced = false;
        let payload = &p["payload"];
        let binding = |k: &str| -> Result<Option<&str>> {
            let top = opt(p, k)?;
            let inner = opt(payload, k)?;
            if top.is_some() && inner.is_some() && top != inner {
                return Err(BAD);
            }
            Ok(top.or(inner))
        };
        let dispatch = binding("dispatch")?;
        let task = binding("task")?;
        if matches!(
            kind,
            "worker_done" | "heartbeat" | "escalation" | "decision_gate"
        ) || dispatch.is_some()
        {
            let d = dispatch.ok_or(BAD)?;
            let w = self.worker(d)?;
            if to.starts_with('@') || w.session != a.session || Some(w.task.as_str()) != task {
                return Err(NO);
            }
            if !w.active() {
                if kind == "worker_done" && p["outcome"] == w.outcome {
                    return self
                        .mail
                        .iter()
                        .find(|v| v["dispatch"] == d && v["type"] == kind)
                        .cloned()
                        .ok_or(MISSING);
                }
                return Err(Error::Invalid("inactive"));
            }
            to = mailbox.clone();
            match kind {
                "worker_done" => {
                    let outcome = req(p, "outcome")?;
                    if !matches!(outcome, "succeeded" | "failed") {
                        return Err(BAD);
                    }
                    self.settle(c, d, outcome, Some(body), policy)?
                }
                "escalation" => {
                    let w = self.workers.iter_mut().find(|w| w.id == d).ok_or(MISSING)?;
                    w.escalations = w.escalations.saturating_add(1);
                    if w.escalations >= 3 {
                        self.settle(c, d, "failed", Some("circuit breaker"), policy)?
                    }
                }
                "decision_gate" => {
                    let mut arg = payload.clone();
                    if !arg.is_object() {
                        return Err(BAD);
                    }
                    arg["task"] = json!(task);
                    let opened = self.gate(&arg)?;
                    coerced = opened["coerced"] == true;
                    gate = opened["id"].clone()
                }
                _ => {}
            }
        }
        if kind == "question" && task.is_some() {
            if !manager && dispatch.is_none() {
                return Err(NO);
            }
            let mut arg = p.clone();
            arg["task"] = json!(task);
            arg["question"] = json!(subject);
            let opened = self.gate(&arg)?;
            coerced = opened["coerced"] == true;
            gate = opened["id"].clone()
        }
        let stamp = now();
        let v = json!({"id":id,"run":self.id,"thread_id":thread,"from":a.session,"to":to,"type":kind,"subject":subject,"body":body,"payload":payload,"coerced":coerced,"attachments":p["attachments"],"options":p["options"],"priority":priority,"read":false,"time":stamp,"dispatch":dispatch,"task":task,"gate":gate,"status":"pending","outcome":p["outcome"],"sequence":self.mail.len()+1});
        if kind == "handoff" && p["non_delegating"] != true && a.session.starts_with("chat:") {
            let target = if to == mailbox {
                &self.coordinator
            } else {
                &to
            };
            if target.starts_with("chat:")
                && target != a.session
                && !self
                    .workers
                    .iter()
                    .any(|w| &w.session == target && w.host != "local")
            {
                c.execute(
                    "INSERT OR REPLACE INTO delegation VALUES(?,?,?,?,NULL)",
                    params![a.session, target, id, stamp],
                )?;
            }
        }
        c.execute("INSERT INTO delivery(id,recipient) VALUES(?,?)", [&id, &to])?;
        self.mail.push(v.clone());
        Ok(v)
    }
}

fn argument(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b))
    {
        return value.to_owned();
    }
    let mut quoted = String::from("\"");
    for c in value.chars() {
        if "$`\\\"".contains(c) {
            quoted.push_str("\\");
        }
        if c.is_control() {
            quoted.push_str(" ");
        } else {
            quoted.push(c);
        }
    }
    quoted.push_str("\"");
    quoted
}
