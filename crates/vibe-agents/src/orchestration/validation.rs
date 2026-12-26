#![deny(unsafe_code)]
use super::*;
/// Shared preflight: clients may run this before starting or connecting to a host.
pub fn validate(method: &str, p: &Value) -> Result<()> {
    if !p.is_object() || p.get("previous_dispatch").is_some() {
        return Err(BAD);
    }
    if method == "worker_start"
        && let Some(s) = p["worktree"].as_str()
        && !matches!(s, "current" | "new-child" | "new-top-level")
        && !s
            .strip_prefix("path:")
            .is_some_and(|p| Path::new(p).is_absolute())
    {
        return Err(BAD);
    }
    for name in [
        "run",
        "host",
        "parent",
        "agent",
        "repo",
        "worktree",
        "terminal",
        "dispatch",
        "task",
        "to",
        "from",
        "chat",
        "for",
        "thread_id",
        "model",
        "effort",
        "source",
        "terminal_state",
        "type",
    ] {
        opt(p, name)?;
    }
    for name in [
        "preamble",
        "unread",
        "peek",
        "all",
        "wait",
        "tasks",
        "messages",
        "keep_open",
        "full",
        "interrupt",
        "session",
        "working",
        "removed",
        "non_delegating",
    ] {
        if p.get(name).is_some_and(|v| !v.is_boolean()) {
            return Err(BAD);
        }
    }
    for name in ["item", "limit"] {
        if p.get(name)
            .is_some_and(|v| v.as_u64().is_none_or(|n| n == 0))
        {
            return Err(BAD);
        }
    }
    if p.get("cursor")
        .is_some_and(|v| v.as_u64().is_none() && v.as_str().is_none_or(|s| s.trim().is_empty()))
    {
        return Err(BAD);
    }
    if p.get("timeout_ms")
        .is_some_and(|v| v.as_u64().is_none_or(|n| n > 1800000))
    {
        return Err(BAD);
    }
    match method {
        "worker_read"
            if !matches!(
                opt(p, "source")?,
                None | Some("auto" | "terminal" | "transcript")
            ) =>
        {
            return Err(BAD);
        }
        "worker_list"
            if !matches!(
                opt(p, "terminal_state")?,
                None | Some(
                    "active"
                        | "reclaimable"
                        | "retained"
                        | "released"
                        | "release_unknown"
                        | "release_pending"
                )
            ) =>
        {
            return Err(BAD);
        }
        "dispatch_show" if p.get("item").is_some() == p.get("dispatch").is_some() => {
            return Err(BAD);
        }
        "worker_start" if p.get("item").is_some() && p.get("task").is_some() => return Err(BAD),
        "run_use" | "run_show" => {
            req(p, "run")?;
        }
        "reset" => {
            if ["all", "tasks", "messages"]
                .iter()
                .filter(|k| p[**k] == true)
                .count()
                != 1
                || p.get("yes").is_some()
            {
                return Err(BAD);
            }
        }
        "ask" => {
            if p.get("resume").is_some() && p.get("options").is_some() {
                return Err(Error::Invalid(
                    "--options applies only to new questions; omit --options when using --resume",
                ));
            }
            if opt(p, "question")?.is_some() == opt(p, "resume")?.is_some() {
                return Err(BAD);
            }
            if let Some(options) = p.get("options") {
                match options {
                    Value::Array(a)
                        if !a.is_empty()
                            && a.iter()
                                .all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())) => {}
                    Value::String(s) if s.split(',').all(|v| !v.trim().is_empty()) => {}
                    _ => return Err(BAD),
                }
            }
        }
        "check" => {
            if ["all", "peek", "unread"]
                .iter()
                .filter(|k| p[**k] == true)
                .count()
                > 1
            {
                return Err(BAD);
            }
            if let Some(types) = opt(p, "types")? {
                if types.split(',').any(|k| !MAIL_TYPES.contains(&k)) {
                    return Err(Error::Invalid(
                        "invalid types: expected status, dispatch, worker_done, merge_ready, escalation, handoff, decision_gate, question, heartbeat, reply",
                    ));
                }
            }
        }
        "send" => {
            req(p, "subject")?;
            let kind = req(p, "type")?;
            if !MAIL_TYPES.contains(&kind)
                || kind == "reply"
                || kind != "worker_done" && p.get("outcome").is_some()
            {
                return Err(BAD);
            }
            if kind == "worker_done" && p["to"].as_str().is_some_and(|s| s.starts_with("@")) {
                return Err(Error::Invalid(
                    "worker_done requires a single dispatch; omit the group --to and specify --dispatch and --task",
                ));
            }
            if matches!(kind, "decision_gate" | "escalation")
                && p.get("payload").is_some_and(|v| !v.is_object())
            {
                return Err(BAD);
            }
            if kind == "worker_done" {
                req(p, "body")?;
            }
            if let Some(to) = opt(p, "to")? {
                if to.strip_prefix("run:").is_some_and(|s| s.trim().is_empty()) {
                    return Err(Error::Invalid("run: needs a run ID; nothing sent"));
                }
                if matches!(kind, "worker_done" | "heartbeat") && to.starts_with('@') {
                    return Err(BAD);
                }
            }
        }
        "reply" => {
            req(p, "id")?;
            req(p, "body")?;
        }
        "task_update" => {
            if p.get("status").is_some() && p.get("note").is_some() {
                return Err(Error::Invalid(
                    "use --status or --note, not both; send progress separately",
                ));
            }
            let note = opt(p, "note")?;
            if note.is_some() == p.get("status").is_some()
                || note.is_some() && p.get("result").is_some()
            {
                return Err(BAD);
            }
            if note.is_none() {
                serde_json::from_value::<Status>(p["status"].clone()).map_err(|_| BAD)?;
            }
        }
        _ => {}
    }
    Ok(())
}
