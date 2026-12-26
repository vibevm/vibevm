#![deny(unsafe_code)]
use super::{surface::*, *};
use serde_json::{Value, json};
pub const SPECS: &[Spec] = &[
    ("run-create", "!objective request", "objective"),
    ("run-use", "!run request", "run"),
    ("run-show", "!run", "run"),
    ("run-list", "?full limit cursor", ""),
    ("run-current", "", ""),
    ("handover", "!successor request", "successor"),
    ("request-show", "!request", "request"),
    ("reset", "run ?tasks ?messages ?all apply request", ""),
    (
        "task-create",
        "run title brief spec parent +dependencies request",
        "brief",
    ),
    ("task-update", "run !id status note result request", "id"),
    ("task-list", "run ?all ?removed limit cursor", ""),
    (
        "send",
        "run from to item !type !subject body payload outcome dispatch task priority thread-id ?interrupt request",
        "",
    ),
    ("reply", "run from !id !body request", "id"),
    (
        "check",
        "run from terminal types ?peek ?all ?unread ?wait timeout-ms limit cursor request",
        "",
    ),
    ("inbox", "run terminal types limit cursor", ""),
    (
        "ask",
        "run from to question options resume ?wait timeout-ms request",
        "question",
    ),
    ("gate-create", "run !task !question options request", ""),
    ("gate-list", "run", ""),
    ("gate-resolve", "run !id !resolution request", "id"),
    (
        "worker-start",
        "run from item task brief spec agent model effort worktree repo ?keep-open request",
        "spec",
    ),
    ("worker-stop", "run !dispatch request", "dispatch"),
    ("worker-release", "run !dispatch request", "dispatch"),
    ("worker-abandon", "run !dispatch request", "dispatch"),
    ("worker-keep-open", "run !dispatch request", "dispatch"),
    ("allow-auto-close", "run !dispatch request", "dispatch"),
    ("worker-list", "run terminal-state limit cursor", ""),
    (
        "worker-read",
        "run !dispatch source limit cursor",
        "dispatch",
    ),
    ("worker-show", "run !dispatch", "dispatch"),
    ("worker-ack", "run !dispatch request", "dispatch"),
    ("dispatch-show", "run dispatch item ?preamble", "dispatch"),
    ("tick", "run agent worktree request", ""),
    ("trust-plan", "!workspace +env", "workspace"),
    ("trust-apply", "!workspace !apply +env", "workspace"),
    ("crew", "run", ""),
    ("approvals", "run", ""),
    (
        "approve",
        "run !dispatch !prompt !reason ?session request",
        "",
    ),
    ("deny", "run !dispatch !prompt !reason request", ""),
];
pub fn statuses() -> Value {
    json!({"planned":"запланирована","in_progress":"в работе","waiting_for_you":"ждёт вас","done":"готово","cancelled":"отменена"})
}
fn labels(v: &mut Value) {
    if let Some(items) = v.as_array_mut() {
        for item in items {
            labels(item)
        }
    } else if v.is_object() {
        if let Some(key) = v["status"].as_str()
            && let Some(label) = statuses().get(key)
        {
            v["status_ru"] = label.clone()
        }
        for key in ["items", "tasks"] {
            if let Some(rows) = v.get_mut(key) {
                labels(rows)
            }
        }
    }
}
pub fn run(command: &str, mut p: Value) -> Result<Value> {
    let method = command.replace('-', "_");
    if let Some(s) = p["status"].as_str() {
        let s = match s {
            "in-progress" => "in_progress",
            "scheduled" => "planned",
            s => s,
        };
        let states = statuses();
        let key = states
            .as_object()
            .unwrap()
            .iter()
            .find(|(k, v)| k.as_str() == s || *v == s)
            .context("invalid task status")?
            .0;
        p["status"] = json!(key)
    }
    if command == "task-create" || command == "worker-start" {
        ensure!(
            ["brief", "spec", "item", "task"]
                .iter()
                .filter(|k| p.get(**k).is_some())
                .count()
                == 1,
            "expected one task selector or brief"
        )
    }
    if let Some(raw) = p["payload"].as_str() {
        p["payload"] = serde_json::from_str(raw).context("--payload expects JSON")?;
    }
    if matches!(command, "trust-plan" | "trust-apply") {
        if let Some(entries) = p["env"].as_array() {
            let mut env = serde_json::Map::new();
            for entry in entries {
                let (key, value) = entry
                    .as_str()
                    .and_then(|s| s.split_once('='))
                    .context("--env expects KEY=VALUE")?;
                ensure!(
                    !key.is_empty()
                        && key.bytes().enumerate().all(|(i, b)| b == b'_'
                            || b.is_ascii_alphabetic()
                            || (i > 0 && b.is_ascii_digit())),
                    "invalid --env key"
                );
                ensure!(
                    env.insert(key.into(), json!(value)).is_none(),
                    "duplicate --env key"
                );
            }
            p["env"] = Value::Object(env);
        } else if let Ok(dir) = std::env::var("CLAUDE_CONFIG_DIR") {
            p["claude_config_dir"] = json!(dir);
        }
    }
    vibe_agents::orchestration::validate(&method, &p)?;
    if p.get("request").is_none() {
        p["request"] = json!(request_id())
    }
    if matches!(command, "worker-start" | "send" | "tick") {
        p["cwd"] = json!(std::env::current_dir()?);
    }
    if session()?.is_none() {
        runtime::ensure_running()?
    }
    for key in ["terminal", "to"] {
        if let Some(value) = p[key].as_str() {
            p[key] = json!(link_cmd::reference(value, key)?);
        }
    }
    let verb = match method.as_str() {
        "trust_plan" => "trust.plan".to_owned(),
        "trust_apply" => "trust.apply".to_owned(),
        _ => format!("orch.{method}"),
    };
    let mut result = if command == "ask" && (p["wait"] == true || p.get("resume").is_some()) {
        poll_question(p.clone())?
    } else {
        rpc(&verb, p.clone())?
    };
    if result.is_object() {
        result["request"] = p["request"].clone()
    }
    if command.starts_with("task-") {
        labels(&mut result)
    }
    Ok(result)
}

// Never monopolize the daemon reader while another connection needs to reply.
fn poll_question(mut p: Value) -> Result<Value> {
    use std::time::{Duration, Instant};
    let timeout = p["timeout_ms"].as_u64().unwrap_or(600000);
    let deadline = Instant::now() + Duration::from_millis(timeout);
    loop {
        let last = Instant::now() >= deadline;
        p["poll"] = json!(true);
        p["timeout_ms"] = json!(0);
        p["final_poll"] = json!(last);
        let mut v = rpc("orch.ask", p)?;
        if v["timed_out"] != true {
            return Ok(v);
        }
        let id = text(&v, "id")?;
        if last {
            v["resume_hint"] = json!(format!("--resume {id} --timeout-ms {timeout}"));
            v["timeout_ms"] = json!(timeout);
            return Ok(v);
        }
        p = json!({"resume":id,"run":v["run"]});
        std::thread::sleep(
            Duration::from_millis(200).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}
