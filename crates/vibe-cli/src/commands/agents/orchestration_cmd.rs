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
    (
        "task-update",
        "run !id status note note-file result request",
        "id",
    ),
    ("task-list", "run ?all ?removed limit cursor", ""),
    (
        "send",
        "run from to item !type !subject body body-file +attach payload outcome dispatch task priority thread-id ?interrupt request",
        "",
    ),
    ("reply", "run from !id body body-file request", "id"),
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
    if matches!(command, "send" | "reply" | "task-update") {
        prepare_files(&mut p)?;
    }
    if command == "inbox"
        && let (Some(run), Some(target)) = (p["run"].as_str(), p["terminal"].as_str())
    {
        ensure!(
            !target
                .trim()
                .strip_prefix("run:")
                .is_some_and(|id| id != run),
            "cross-run inbox: --terminal does not match --run"
        );
    }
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
    if command == "check"
        && let Some(types) = p["types"].as_str()
    {
        use vibe_agents::orchestration::MAIL_TYPES;
        let invalid: Vec<_> = types
            .split(',')
            .filter(|t| !MAIL_TYPES.contains(t))
            .collect();
        ensure!(
            invalid.is_empty(),
            "invalid --types {invalid:?}: expected {}",
            MAIL_TYPES.join(", ")
        );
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
        poll_question(p.clone())
    } else {
        rpc(&verb, p.clone())
    };
    if verb.starts_with("orch.") && vibe_agents::orchestration::records_request(&method, &p) {
        result = recover_timeout(
            result,
            text(&p, "request")?,
            &std::env::args_os()
                .skip(1)
                .map(|s| s.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
        );
    }
    let mut result = result?;
    if command == "inbox"
        && let Some(run) = p["run"].as_str()
    {
        validate_page(run, &result)?;
    }
    if result.is_object() {
        result["request"] = p["request"].clone()
    }
    if command.starts_with("task-") {
        labels(&mut result)
    }
    Ok(result)
}

// Construct timeout diagnostics from a whitelist, never from argv or RPC text.
fn recover_timeout(result: Result<Value>, request: &str, args: &[String]) -> Result<Value> {
    let envelope = |v: &Value| {
        v["timed_out"] == true
            || v["status"] == "timeout"
            || v["error"]["code"]
                .as_str()
                .is_some_and(|code| code.contains("timeout") || code.contains("timed_out"))
    };
    let timed_out = match &result {
        Ok(v) => envelope(v),
        Err(e) => e.chain().any(|cause| {
            let msg = cause.to_string().to_ascii_lowercase();
            msg.contains("timeout")
                || msg.contains("timed out")
                || msg.contains("timed_out")
                || cause.downcast_ref::<std::io::Error>().is_some_and(|io| {
                    io.kind() == std::io::ErrorKind::TimedOut
                        || io
                            .get_ref()
                            .and_then(|e| {
                                e.downcast_ref::<vibe_agents::runtime::local::HostFailure>()
                            })
                            .is_some_and(|h| envelope(&h.0))
                })
        }),
    };
    if !timed_out {
        return result;
    }
    let safe = |id: &str| {
        !id.is_empty()
            && !id.starts_with('-')
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            && ![
                "ghp_", "sk-", "bearer", "password", "secret", "api_key", "api-key",
            ]
            .iter()
            .any(|k| id.to_ascii_lowercase().starts_with(k))
    };
    ensure!(safe(request), "Timeout / Тайм-аут: [redacted]");
    let mut recovery = vibe_agents::orchestration::recovery(request, args);
    let hint = if recovery["blocked"] == true {
        format!("Timeout / Тайм-аут: {request}; recovery blocked / восстановление заблокировано")
    } else {
        format!("Timeout / Тайм-аут: vibe agents orchestration request-show {request}")
    };
    let Ok(v) = result else {
        anyhow::bail!("{hint}")
    };
    recovery["hint"] = json!(hint);
    let mut out =
        json!({"status":"timeout","timed_out":true,"request":request,"recovery":recovery});
    if let Some(ms) = v["timeout_ms"].as_u64() {
        out["timeout_ms"] = json!(ms);
        if let Some(id) = v["id"].as_str().filter(|id| safe(id))
            && v.get("resume_hint").is_some()
            && recovery["blocked"] != true
        {
            out["id"] = json!(id);
            out["resume_hint"] = json!(format!("--resume {id} --timeout-ms {ms}"));
        }
    }
    if v["items"] == json!([]) {
        out["items"] = json!([]);
    }
    Ok(out)
}

#[test]
fn timeout_hides_details_and_blocks_credential_flags() {
    let detail = "timed out Bearer private ghp_123 sk-123 password=bad secret=hidden api_key=foo";
    let error = recover_timeout(Err(anyhow::anyhow!(detail)), "req1", &[]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Timeout / Тайм-аут: vibe agents orchestration request-show req1"
    );
    let host = vibe_agents::runtime::local::HostFailure(
        json!({"error":{"code":"timeout","message":"Ошибка ghp_private"}}),
    );
    let hidden = recover_timeout(Err(std::io::Error::other(host).into()), "req1", &[]).unwrap_err();
    assert_eq!(hidden.to_string(), error.to_string());
    for flag in ["--api-key=private", "--password", "--secret", "--bearer"] {
        let v = recover_timeout(
            Ok(json!({"status":"timeout","error":detail,"retry":detail})),
            "request_secret",
            &[flag.into(), "private".into()],
        )
        .unwrap();
        assert_eq!(v["recovery"]["blocked"], true);
        assert!(!v.to_string().contains("private"));
        assert!(!v.to_string().contains("request-show"));
    }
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

fn validate_page(run: &str, page: &Value) -> Result<()> {
    ensure!(
        page.get("run").is_none_or(|id| id == run),
        "cross-run inbox response"
    );
    let rows = page["items"]
        .as_array()
        .context("incompatible inbox response")?;
    vibe_agents::orchestration::validate_inbox(run, rows).context("cross-run inbox response")
}

fn bounded_file(path: &std::path::Path, limit: u64) -> Result<Vec<u8>> {
    use std::{fs, io::Read};
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file(),
        "expected a regular file, not a symlink or directory"
    );
    ensure!(meta.len() <= limit, "file exceeds {limit} bytes");
    let file = fs::File::open(path)?;
    ensure!(
        file.metadata()?.is_file() && fs::symlink_metadata(path)?.is_file(),
        "not a regular file"
    );
    let mut bytes = vec![];
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "file exceeds {limit} bytes");
    Ok(bytes)
}
fn prepare_files(p: &mut Value) -> Result<()> {
    use std::path::Path;
    use vibe_agents::orchestration::Engine;
    let args = p.as_object_mut().context("missing arguments")?;
    for field in ["body", "note"] {
        let Some(path) = args.remove(&format!("{field}_file")) else {
            continue;
        };
        ensure!(
            !args.contains_key(field),
            "--{field} and --{field}-file are mutually exclusive"
        );
        ensure!(
            field != "note" || !(args.contains_key("status") || args.contains_key("result")),
            "--note-file conflicts with --status and --result"
        );
        let bytes = bounded_file(Path::new(path.as_str().context("missing path")?), 65536)
            .with_context(|| format!("invalid --{field}-file"))?;
        let text = String::from_utf8(bytes)
            .with_context(|| format!("--{field}-file must contain UTF-8"))?;
        args.insert(field.into(), json!(text));
    }
    if let Some(files) = args.remove("attach") {
        let files = files.as_array().context("invalid --attach")?;
        ensure!(
            files.len() <= Engine::MAX_ATTACHMENTS,
            "too many attachments"
        );
        let mut attachments = Vec::new();
        for file in files {
            let path = Path::new(file.as_str().context("missing --attach path")?);
            let data =
                bounded_file(path, Engine::MAX_ATTACHMENT_BYTES).context("invalid --attach")?;
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .context("invalid attachment name")?;
            attachments.push(Engine::attachment(name, &data)?);
        }
        args.insert("attachments".into(), Value::Array(attachments));
    }
    Ok(())
}
#[test]
fn reject_foreign_peer_page() {
    assert!(validate_page("a", &json!({"items":[{"run":"a"},{"run":"b"}]})).is_err());
    assert!(validate_page("a", &json!({"run":"b","items":[]})).is_err());
}

pub(super) fn formatted_check(page: &Value) -> Option<String> {
    let rows = page["items"].as_array().filter(|rows| !rows.is_empty())?;
    let mut messages = rows
        .iter()
        .map(vibe_agents::orchestration::format_mail)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if let Some(cursor) = page["cursor"].as_str() {
        messages.push(format!("Next page: --cursor {cursor}"));
    }
    Some(messages.join("\n\n"))
}

#[test]
fn invalid_check_types_name_bad_values_and_public_choices() {
    for flag in ["--type", "--types"] {
        let args = Invocation {
            args: vec![
                "check".into(),
                flag.into(),
                "bogus,worker_done,unknown".into(),
            ],
        };
        let err = execute("orchestration", args, vec![], false)
            .unwrap_err()
            .to_string();
        for name in [
            "bogus",
            "unknown",
            "status",
            "dispatch",
            "worker_done",
            "merge_ready",
            "escalation",
            "handoff",
            "decision_gate",
            "question",
            "heartbeat",
        ] {
            assert!(err.contains(name), "{err}");
        }
    }
}

#[test]
fn formatted_check_hints_only_for_peers() {
    let mut row =
        json!({"id":"msg_1","from":"term_abc","type":"handoff","subject":"Review","body":"Ready"});
    let text = formatted_check(&json!({"items":[row]})).unwrap();
    assert_eq!(
        text,
        "handoff term_abc: Review\nReady\nvibe agents orchestration reply --id msg_1"
    );
    for sender in ["item:1", "background-task:2", "wake:3"] {
        row["from"] = json!(sender);
        assert!(
            !formatted_check(&json!({"items":[row]}))
                .unwrap()
                .contains("reply --id")
        );
    }
}
