#![deny(unsafe_code)]
use super::{surface::*, *};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
pub const SPECS: &[Spec] = &[
    ("list", "worktree ?include-visual-layouts", ""),
    ("read", "terminal worktree cursor ?screen limit", "terminal"),
    (
        "send",
        "terminal worktree text ?enter ?interrupt retry-request wait-submit",
        "terminal",
    ),
    ("create", "name cwd worktree ?focus", ""),
    ("split", "!terminal name cwd orientation ?focus", "terminal"),
    ("rename", "!terminal !name", "terminal name"),
    ("close", "terminal worktree apply tab ?all", "terminal"),
    ("wait", "terminal worktree timeout request", "terminal"),
];
pub const DAEMON: &[Spec] = &[("status", "", ""), ("restart", "apply", "")];
pub fn launch(p: &Value, provider: &str, parent: Option<&Value>) -> Result<Value> {
    ensure!(
        p["focus"] != true,
        "--focus is not supported; use vibe agents attach <id> after launch"
    );
    ensure!(session()?.is_none(), "forbidden");
    ensure!(
        p["cwd"].is_null() || p["worktree"].is_null(),
        "conflicting cwd and worktree"
    );
    let cwd = if let Some(s) = p["worktree"].as_str() {
        worktree_cmd::resolve(s)?
    } else if let Some(s) = p["cwd"].as_str().or_else(|| parent?["cwd"].as_str()) {
        PathBuf::from(s).canonicalize()?
    } else {
        std::env::current_dir()?
    };
    ensure!(cwd.is_dir(), "not a directory");
    let orientation = p["orientation"].as_str().unwrap_or("horizontal");
    ensure!(
        matches!(orientation, "horizontal" | "vertical"),
        "invalid split orientation"
    );
    let mut request = json!({"provider":provider,"cwd":cwd,"name":p["name"],
        "orientation":orientation,"split_from":parent.map(|r|&r["id"])});
    if let Some(agent) = vibe_agents::Tier1Agent::from_app(provider) {
        let installed = runtime::installed(agent)?;
        request["installed"] = json!(installed);
        request["consented"] = json!(runtime::hooks(agent, None)?.unwrap_or(installed));
    }
    runtime::ensure_running()?;
    let mut result = rpc("pty.open", request)?;
    let id = result["id"]
        .as_str()
        .with_context(|| result["message"].to_string())?;
    result["attach_hint"] = json!(format!("vibe agents attach {id}"));
    Ok(result)
}
pub fn list(p: &Value, agents: bool) -> Result<Value> {
    if let Some(state) = p["state"].as_str() {
        serde_json::from_value::<vibe_agents::AttentionState>(json!(state))?;
    }
    let root = p["worktree"]
        .as_str()
        .filter(|s| *s != "all")
        .map(worktree_cmd::resolve)
        .transpose()?;
    let mut rows = rpc("pty.roster", json!({}))?;
    rows.as_array_mut().context("missing roster")?.retain(|r| {
        (!agents || r["kind"] == "agent")
            && root.as_ref().is_none_or(|root| {
                r["cwd"]
                    .as_str()
                    .is_some_and(|s| std::path::Path::new(s).starts_with(root))
            })
            && (p["state"].is_null() || p["state"] == r["attention_state"])
    });
    Ok(rows)
}
fn restarted(mut health: Value, plan: &Value) -> Value {
    health["stopped_sessions"] = plan["live_terminals"].clone();
    health
}
#[test]
fn restart_reports_old_count_and_new_health() {
    let health = restarted(json!({"count":0,"pid":42}), &json!({"live_terminals":3}));
    assert_eq!(health, json!({"count":0,"pid":42,"stopped_sessions":3}));
}
fn daemon(cmd: &str, p: &Value) -> Result<Value> {
    ensure!(session()?.is_none(), "forbidden");
    let mut v = runtime::health(None)?;
    if cmd == "restart" {
        if v["severed"] != true {
            v["notice"] = json!("Daemon is not severed; restart refused");
            return Ok(v);
        }
        let identity = &v["identity"];
        ensure!(
            v["running"] == true
                && identity["pid"].is_u64()
                && identity["pid"] == v["pid"]
                && identity["start_ticks"].is_u64()
                && !text(identity, "boot_id")?.is_empty()
                && v["count"].is_u64(),
            "unverifiable daemon"
        );
        let plan = json!({"action":"terminal-daemon restart","identity":identity,"live_terminals":v["count"]});
        confirm_plan(p, &plan)?;
        {
            rpc("service.shutdown", json!({"restart":plan}))?;
            let end = Instant::now() + Duration::from_secs(5);
            while runtime::health(None)?["running"] == true {
                ensure!(Instant::now() < end, "shutdown unverified");
                std::thread::sleep(Duration::from_millis(50))
            }
        }
        runtime::ensure_running()?;
        v = restarted(runtime::health(None)?, &plan);
    }
    Ok(daemon_status(v, &runtime::root()?))
}
fn daemon_status(mut v: Value, dir: &std::path::Path) -> Value {
    v["liveness"] = json!(if v["running"] == true {
        "live"
    } else if dir.join("runtime.json").try_exists().unwrap_or(true) {
        "unverifiable"
    } else {
        v["severed"] = json!(false);
        "exited"
    });
    v
}
#[test]
fn daemon_status_tracks_runtime_file_not_persistent_directory() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let state = dir.join("runtime.json");
    std::fs::write(&state, "{}")?;
    let health = json!({"running":false,"severed":true});
    assert_eq!(
        daemon_status(health.clone(), dir)["liveness"],
        "unverifiable"
    );
    assert_eq!(
        daemon_status(json!({"running":true}), dir)["liveness"],
        "live"
    );
    std::fs::remove_file(state)?;
    let exited = daemon_status(health, dir);
    assert_eq!(exited["liveness"], "exited");
    assert_eq!(exited["severed"], false);
    Ok(())
}
fn read(id: &str, p: &Value, cursor: u64) -> Result<Value> {
    let mut snap = rpc("vibe.pty.bind", json!({"id":id}))?;
    let limit = p["limit"].as_u64().unwrap_or(200) as usize;
    if let Some(lines) = snap["screen"].as_array_mut() {
        let n = lines.len();
        let start = usize::try_from(cursor)?.min(n);
        let end = (start + limit).min(n);
        *lines = lines[start..end].to_vec();
        if end < n {
            snap["cursor"] = json!(end);
            snap["warning"] = json!(format!(
                "vibe agents terminal read --terminal '{id}' --limit {limit} --cursor {end} --host local"
            ))
        }
    }
    Ok(snap)
}
fn wait(id: &str, request: Option<&str>, seconds: u64) -> Result<Value> {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        let v = rpc("delivery.observe", json!({"id":id,"request":request}))?;
        let r = &v["receipt"];
        if r["submittedAt"].is_number() && request.is_none_or(|key| r["requestId"] == key) {
            return Ok(r.clone());
        }
        if Instant::now() >= end {
            return Ok(json!({"pending":true,"timed_out":true,"request":request,"receipt":r}));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn send(id: &str, shell: bool, p: &Value, submit: bool) -> Result<Value> {
    if shell {
        ensure!(p["retry_request"].is_null(), "cannot replay shell input");
        let mut data = p["text"].as_str().unwrap_or_default().to_owned();
        if submit {
            data.push('\r')
        }
        let result = rpc(
            "pty.send",
            json!({"id":id,"text":data,"client":"cli","rows":24,"cols":80}),
        )?;
        ensure!(result["written"] == data.len(), "partial write");
        return Ok(result);
    }
    let message =
        text(p, "text").context("bare Enter refused; use vibe agents orchestration reply")?;
    let v = if let Some(key) = p["retry_request"].as_str() {
        rpc("delivery.observe", json!({"id":id,"request":key}))
            .context("missing receipt; replay only, nothing sent")?
    } else {
        let key = request_id();
        rpc("delivery.send",json!({"id":id,"text":message,"submit":submit,"interrupt":p["interrupt"]==true,"request":key})).with_context(||format!("delivery outcome uncertain; retry only with --retry-request {key}"))?
    };
    let mut r = v["receipt"].clone();
    ensure!(r.is_object(), "missing delivery receipt");
    let request = text(&r, "requestId")?.to_owned();
    r["wait_hint"] = json!(format!(
        "vibe agents agent wait {id} --request {request} --host local"
    ));
    if r["held"] == "asking" {
        r["hint"] = json!(
            "Use vibe agents orchestration reply --id <id> --body <answer> or vibe agents orchestration approve --dispatch <id> --prompt <id> --reason <reason> or vibe agents orchestration deny --dispatch <id> --prompt <id> --reason <reason>"
        )
    }
    if let Some(seconds) = p["wait_submit"].as_u64()
        && !r["submittedAt"].is_number()
    {
        return wait(id, Some(&request), seconds);
    }
    Ok(r)
}
pub fn run(group: &str, cmd: &str, p: Value) -> Result<Value> {
    if group == "terminal-daemon" {
        return daemon(cmd, &p);
    }
    let agent = group == "agent";
    if cmd == "create" {
        return launch(&p, "shell", None);
    }
    if cmd == "list" {
        return list(&p, agent);
    }
    let submit = agent || p["enter"] == true;
    let cursor = p["cursor"]
        .as_str()
        .map(str::parse::<u64>)
        .transpose()?
        .unwrap_or(0);
    ensure!(
        p["screen"] != true || p["cursor"].is_null(),
        "--screen conflicts with --cursor"
    );
    ensure!(
        (1..=1000).contains(&p["limit"].as_u64().unwrap_or(1)),
        "invalid limit"
    );
    ensure!(
        p["timeout"].as_u64().unwrap_or(0) <= 3600
            && p["wait_submit"].as_u64().unwrap_or(0) <= 3600,
        "timeout exceeds 3600s"
    );
    if cmd == "send" {
        ensure!(
            submit || p["text"].is_string(),
            "expected --text or --enter"
        );
        ensure!(
            (p["retry_request"].is_null() && p["wait_submit"].is_null())
                || (submit && p["text"].is_string() && p["interrupt"] != true),
            "retry and wait require text submission without interrupt"
        )
    }
    if cmd == "close" {
        ensure!(
            if p["all"] == true {
                p["worktree"].is_string()
                    && p["worktree"] != "all"
                    && p["terminal"].is_null()
                    && p["tab"].is_null()
            } else {
                (p["terminal"].is_string() ^ p["tab"].is_string()) && p["worktree"].is_null()
            },
            "use --terminal <id> or --tab <tab-id> or --worktree <selector> --all"
        );
    }
    let key = if agent { "id" } else { "terminal" };
    let selector = p[key]
        .as_str()
        .map(|s| link_cmd::reference(s, key))
        .transpose()?;
    if cmd == "close" && session()?.is_none() {
        ensure!(runtime::root()?.try_exists()?, "terminal not found");
    }
    let rows = list(&p, agent)?;
    let all = rows.as_array().context("invalid roster")?;
    let mut matches: Vec<_> = all
        .iter()
        .filter(|r| selector.as_ref().is_none_or(|s| r["id"] == *s))
        .collect();
    if cmd == "close" {
        if let Some(tab) = p["tab"].as_str() {
            matches.retain(|r| r["tab_id"] == tab);
        }
        ensure!(!matches.is_empty(), "terminal not found");
        let mut ids = matches
            .iter()
            .map(|r| text(r, "id"))
            .collect::<Result<Vec<_>>>()?;
        ids.sort_unstable();
        if p["tab"].is_string() || p["all"] == true {
            confirm_plan(
                &p,
                &json!({"action":"terminal close","ids":ids,"tab":p["tab"],"worktree":p["worktree"],"profile":state_dir()?}),
            )?;
        } else {
            ensure!(matches.len() == 1, "ambiguous terminal");
        }
        let result = rpc("pty.terminate", json!({"ids":ids,"confirmed":true}))?;
        let after = rpc("pty.roster", json!({})).ok();
        return close_receipt(result, &ids, after.as_ref());
    }
    ensure!(matches.len() == 1, "missing or ambiguous terminal");
    let row = matches[0];
    let id = text(row, "id")?;
    match cmd {
        "show" => Ok(row.clone()),
        "split" => launch(&p, "shell", Some(row)),
        "rename" => chat_cmd::rename(json!({"id":id,"name":p["name"]})),
        "read" => read(id, &p, cursor),
        "send" => send(id, row["kind"] == "shell", &p, submit),
        "wait" => wait(
            id,
            p["request"].as_str(),
            p["timeout"].as_u64().unwrap_or(30),
        ),
        _ => anyhow::bail!("unknown terminal operation"),
    }
}

fn close_receipt(mut result: Value, ids: &[&str], after: Option<&Value>) -> Result<Value> {
    let verdict = match after.and_then(Value::as_array) {
        _ if result["liveness"] == "live" => "live",
        Some(rows)
            if rows
                .iter()
                .any(|r| r["id"].as_str().is_some_and(|id| ids.contains(&id))) =>
        {
            "live"
        }
        Some(rows)
            if rows.iter().all(|r| r["id"].is_string())
                && (result["liveness"].is_null() || result["liveness"] == "exited") =>
        {
            "exited"
        }
        _ => "unverifiable",
    };
    result["liveness"] = json!(verdict);
    if verdict != "exited" {
        let envelope = json!({"ok":false,"error":{"code":"stop_unconfirmed","message":format!("Terminal stop unconfirmed: {verdict}")},"receipt":result});
        return Err(
            std::io::Error::other(vibe_agents::runtime::local::HostFailure(envelope)).into(),
        );
    }
    Ok(result)
}
#[test]
fn unconfirmed_close_is_not_success() {
    let ids = ["a"];
    let empty = json!([]);
    assert!(close_receipt(json!({}), &ids, Some(&json!([{"id":"a"}]))).is_err());
    for status in ["live", "unverifiable"] {
        assert!(close_receipt(json!({"liveness":status}), &ids, Some(&empty)).is_err());
    }
    assert!(close_receipt(json!({}), &ids, None).is_err());
    assert!(close_receipt(json!({}), &ids, Some(&empty)).is_ok());
}
