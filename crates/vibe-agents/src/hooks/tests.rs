#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#transport");
use super::{
    installer::*,
    scenarios::{engine, event},
    server::*,
    win_hook::*,
    *,
};
use crate::{BaseState, Tier1Agent::*};
use serde_json::json;
use std::{
    io::Read,
    net::TcpStream,
    sync::{Arc, Mutex},
};
use tempfile::TempDir;
mod live;

fn temp_root() -> (TempDir, std::path::PathBuf) {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    (tmp, root)
}

#[test]
fn coexistence() {
    let (_tmp, root) = temp_root();
    let home = root.as_path();
    let path = home.join(".claude/settings.json");
    fs::create_dir(path.parent().unwrap()).unwrap();
    let orig = "\u{feff}{\n // pinned\n \"theme\":\"dark\",\"hooks\":{\"Stop\":[{\"matcher\":\"\",\"hooks\":[{\"type\":\"command\",\"command\":\"vibe agents hook-emit claude; echo user\"}]}, {\"command\":\"foreign --notify\"}],\"custom\":[]},\n}";
    fs::write(&path, orig).unwrap();
    let mut plan = plan_install(home, &home.join("state"), &[Claude]);
    assert_eq!(
        plan.install(false).results[0].skip_reason,
        Some("consent_missing")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), orig);
    let batch = plan.install(true);
    assert_eq!(
        batch.results[0].state, "installed",
        "{}",
        batch.results[0].detail
    );
    let added = fs::read_to_string(&path).unwrap();
    assert!(added.contains("PreToolUse") && added.contains("foreign --notify"));
    plan.install(true);
    plan.refresh();
    assert_eq!(fs::read_to_string(&path).unwrap(), added);
    assert_eq!(
        fs::read_to_string(path.with_extension("json.bak")).unwrap(),
        orig
    );
    plan.remove();
    assert_eq!(fs::read_to_string(&path).unwrap(), orig);
    plan.remove();
    assert_eq!(fs::read_to_string(&path).unwrap(), orig)
}
#[test]
fn recovery_and_notices() {
    let (_tmp, root) = temp_root();
    let home = root.as_path();
    let mut p = plan_install(home, &home.join("state"), &[Claude, Codex]);
    for t in &p.targets()[..2] {
        fs::create_dir(t.path.parent().unwrap()).unwrap();
        fs::write(&t.path, "{bad").unwrap()
    }
    let batch = p.install(true);
    assert_eq!(batch.paths.lines().count(), 2);
    assert!(batch.notice.contains("Codex"));
    assert_eq!(batch.results[0].failure_kind, Some("parse"));
    p.select(Codex, false);
    assert!(p.retry(&batch).is_none());
    let path = p.targets()[0].path.clone();
    let orig = r#"{"theme":"dark"}"#;
    fs::write(&path, orig).unwrap();
    p.install(true);
    fs::write(&path, [0; 32]).unwrap();
    p.remove();
    assert_eq!(fs::read_to_string(path).unwrap(), orig)
}
#[cfg(unix)]
#[test]
fn permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (_tmp, root) = temp_root();
    let h = root.as_path();
    let mut p = plan_install(h, &h.join("state"), &[Claude, Codex]);
    let path = p.targets()[0].path.clone();
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, "{}").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    let b = p.install(true);
    assert!(b.results[0].detail.contains("permissions"));
    assert_eq!(b.results[1].state, "installed");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let bak = path.with_extension("json.bak");
    symlink(&path, &bak).unwrap();
    assert_eq!(p.install(true).results[0].state, "error");
    fs::remove_file(bak).unwrap();
    p.install(true);
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600)
}
#[test]
fn extensions_and_launch() {
    let (_tmp, root) = temp_root();
    let home = root.as_path();
    let state = home.join("state");
    let mut p = plan_install(home, &state, &Tier1Agent::ALL);
    let path = p
        .targets()
        .iter()
        .find(|t| t.provider == Pi)
        .unwrap()
        .path
        .clone();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let foreign = path.with_file_name("custom.ts");
    fs::write(&foreign, "user").unwrap();
    assert!(
        p.install(true)
            .results
            .iter()
            .all(|s| s.state == "installed")
    );
    let mut srv = HookServer::held(state.clone());
    srv.open().unwrap();
    let ep = srv.endpoint().unwrap();
    for provider in Tier1Agent::ALL {
        let overlay = launch_hook_overlay(provider, ep, "private");
        assert!(!overlay.args.join(" ").contains(&ep.token));
        if provider == Qwen {
            assert_eq!(
                overlay.env["QWEN_CODE_SYSTEM_SETTINGS_PATH"],
                state.join("qwen-settings.json").to_str().unwrap()
            )
        }
    }
    assert!(!home.join(".qwen").exists());
    p.remove();
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(foreign).unwrap(), "user")
}
fn http(ep: &Endpoint, method: &str, path: &str, key: &str, body: &str, len: usize) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", ep.port)).unwrap();
    write!(s,"{method} {path} HTTP/1.1\r\nX-Vibe-Agents-Token: {key}\r\nContent-Length: {len}\r\n\r\n{body}").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}
#[test]
fn http_contract() {
    let (_tmp, root) = temp_root();
    let mut s = HookServer::held(root.join("state"));
    s.open().unwrap();
    let ep = s.endpoint().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            ep.path.metadata().unwrap().permissions().mode() & 0o777,
            0o600
        )
    }
    let k = &ep.token;
    assert!(http(ep, "GET", "/v1/health", k, "", 0).contains("404"));
    assert!(http(ep, "POST", "/v1/hook", "bad", "", 100).contains("403"));
    assert!(http(ep, "POST", "/v1/bad", k, "", 0).contains("404"));
    assert!(http(ep, "POST", "/v1/hook", k, "{", 1).contains("204"));
    assert!(http(ep, "POST", "/v1/hook", k, "", LIMIT + 1).is_empty());
    let body = "\u{feff}\u{feff}{\"slot_key\":\"tab:p\",\"run_token\":\"launch\",\"payload\":{}}";
    for path in ["/hook/claude?x=y", "/a/../hook/claude", "/%2e/hook/claude"] {
        assert!(http(ep, "POST", path, k, body, body.len()).contains("204"))
    }
    let (tx, rx) = std::sync::mpsc::channel();
    s.attach(move |e| Ok(tx.send(e).is_ok())).unwrap();
    assert_eq!(rx.try_iter().count(), 3);
    s.set_enabled(false);
    assert!(http(ep, "POST", "/v1/hook", k, "", 0).contains("404"));
    assert!(wire::json(format!("{}{}", "[".repeat(65), "]".repeat(65)).as_bytes()).is_none())
}
#[test]
fn end_to_end() {
    let (_tmp, root) = temp_root();
    let state = root.join("state");
    let mut srv = HookServer::held(state.clone());
    assert!(!state.exists());
    srv.open().unwrap();
    let mut env = launch_hook_overlay(Claude, srv.endpoint().unwrap(), "launch").env;
    env.insert("VIBE_AGENT_PANE".into(), "tab:p".into());
    let send = |name: &str| {
        let mut stdout = vec![];
        assert_eq!(
            run_hook_emit(
                io::Cursor::new(json!({"hook_event_name":name}).to_string()),
                &mut stdout,
                &env
            ),
            0
        );
        assert_eq!(stdout, b"{}\r\n")
    };
    send("UserPromptSubmit");
    let engine = Arc::new(Mutex::new(engine(Claude)));
    let attach = |srv: &HookServer| {
        let e = engine.clone();
        let mut n = normalize::Normalizer::default();
        srv.attach(move |event| Ok(n.ingest(&mut e.lock().unwrap(), event, 5)))
            .unwrap()
    };
    attach(&srv);
    let status = || {
        engine
            .lock()
            .unwrap()
            .get(&"tab:p".into())
            .unwrap()
            .base_state
    };
    assert_eq!(status(), BaseState::Working);
    srv.stop();
    send("Stop");
    let mut held = HookServer::held(state.clone());
    held.stop();
    held.open().unwrap();
    assert!(held.endpoint().is_none());
    let mut next = HookServer::held(state.clone());
    attach(&next);
    next.open().unwrap();
    assert_eq!(status(), BaseState::Done);
    send("UserPromptSubmit");
    assert_eq!(status(), BaseState::Working)
}
#[test]
fn drain_order_tail_retry() {
    let (_tmp, root) = temp_root();
    let d = root.as_path();
    let add = |n| spool::append(d, event(Claude, json!({"n":n}))).unwrap();
    add(1);
    add(2);
    let p = fs::read_dir(d).unwrap().next().unwrap().unwrap().path();
    let data = fs::read(&p).unwrap();
    assert!(
        spool::drain(d, |e| {
            if e.payload["n"] == 2 {
                Err(invalid())
            } else {
                Ok(true)
            }
        })
        .is_err()
    );
    assert_eq!(fs::read(&p).unwrap(), data);
    let mut events = vec![];
    assert_eq!(
        spool::drain(d, |e| {
            if events.is_empty() {
                add(3)
            }
            events.push(e.payload["n"].as_u64().unwrap());
            Ok(e.is_replay)
        })
        .unwrap(),
        2
    );
    assert_eq!(events, [1, 2]);
    let mut line = fs::read(&p).unwrap();
    line.pop();
    fs::write(&p, &line).unwrap();
    assert_eq!(spool::drain(d, |_| Ok(true)).unwrap(), 0);
    line.extend_from_slice(b"\nmalformed\n");
    fs::write(&p, line).unwrap();
    for i in 0..1024 {
        fs::write(d.join(format!("{i}.jsonl")), []).unwrap()
    }
    assert_eq!(spool::drain(d, |_| Ok(true)).unwrap(), 1);
    assert_eq!(p.metadata().unwrap().len(), 0)
}
#[test]
fn windows_guard_and_identity() {
    assert!(guard(r"\\host\share", Claude).is_none());
    assert!(guard(r"C:\50% off", Claude).is_none());
    assert!(
        guard(r"C:\a(b)&c^d,e;f=g%USERNAME%!", Claude)
            .unwrap()
            .starts_with(r"C:\a^(b^)^&c^^d^,e^;f^=g%^USERNAME%^!")
    );
    let a = |image: &str, created| Ancestor {
        pid: 2,
        image: image.into(),
        created,
        args: vec![],
    };
    assert_eq!(
        identity(
            Claude,
            5,
            [a("CMD.EXE", 4), a("bash.exe", 3), a("claude.exe", 2)]
        )
        .unwrap()
        .start_time,
        "2"
    );
    assert!(identity(Claude, 5, [a("claude.exe", 6)]).is_none());
    assert!(
        identity(
            Claude,
            5,
            [Ancestor {
                args: vec!["-r".into()],
                ..a("node.exe", 1)
            }]
        )
        .is_none()
    )
}
#[test]
fn packed_and_form_delivery() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (_tmp, root) = temp_root();
    let mut srv = HookServer::held(root.join("state"));
    let (tx, rx) = std::sync::mpsc::channel();
    srv.attach(move |e| Ok(tx.send(e).is_ok())).unwrap();
    srv.open().unwrap();
    let ep = srv.endpoint().unwrap();
    let event = event(Claude, json!({"a":"hello world + *"}));
    let form = String::from_utf8(form_body(&event, &Environment::new()).unwrap()).unwrap();
    assert!(form.contains("hello+world+%2B+*"));
    let packed = STANDARD.encode("tab:p\x1ftab\x1flaunch\x1fw\x1flocal\x1f1");
    for (extra, body) in [
        (
            "Content-Type: application/x-www-form-urlencoded".to_owned(),
            form,
        ),
        (
            format!("X-Vibe-Metadata: {packed}"),
            event.payload.to_string(),
        ),
    ] {
        let mut s = TcpStream::connect(("127.0.0.1", ep.port)).unwrap();
        write!(s,"POST /hook/claude HTTP/1.1\r\nX-Vibe-Agents-Token: {}\r\n{extra}\r\nContent-Length: {}\r\n\r\n{body}",ep.token,body.len()).unwrap();
        let mut response = String::new();
        s.read_to_string(&mut response).unwrap();
        assert!(response.contains("204"));
        let incoming = rx.try_recv().unwrap();
        assert_eq!(incoming.payload, event.payload);
        assert_eq!(incoming.launch_token, "launch");
    }
}
#[test]
fn stale_replay() {
    let (_tmp, root) = temp_root();
    let dir = root.as_path();
    let mut s = engine(Claude);
    let mut n = normalize::Normalizer::default();
    let mut e = event(Claude, json!({"hook_event_name":"Stop"}));
    e.launch_token = "retired".into();
    spool::append(dir, e).unwrap();
    assert_eq!(
        spool::drain(dir, |e| Ok(n.ingest(&mut s, e, 10))).unwrap(),
        0
    );
    assert!(s.get(&"tab:p".into()).unwrap().source.is_none());
    assert_eq!(spool::drain(dir, |_| Ok(true)).unwrap(), 0)
}
#[test]
fn concurrent_plans() {
    let (_tmp, root) = temp_root();
    let h = root.as_path();
    let plan = || plan_install(h, &h.join("state"), &[Claude]);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| assert_eq!(plan().install(true).results[0].state, "installed"));
        }
    });
    let mut plan = plan();
    let path = &plan.targets()[0].path;
    let raw = fs::read_to_string(path).unwrap();
    assert_eq!(raw.matches("\"PreToolUse\"").count(), 1);
    assert_eq!(plan.remove().results[0].state, "not_installed");
}
#[test]
fn veto() {
    struct Forbidden;
    impl Read for Forbidden {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("unexpected stdin")
        }
    }
    let mut out = vec![];
    let env = Environment::from([
        ("VIBE_HOOK_PROVIDER".into(), "claude".into()),
        ("CLAUDE_CODE_ENTRYPOINT".into(), "claude-vscode".into()),
    ]);
    assert_eq!(run_hook_emit(Forbidden, &mut out, &env), 0);
    assert_eq!(out, b"{}\r\n")
}

#[test]
fn spool_contention_across_threads_and_subprocesses() {
    if let Ok(dir) = std::env::var("VIBE_TEST_SPOOL_CHILD_DIR") {
        let base: u64 = std::env::var("VIBE_TEST_SPOOL_CHILD_BASE")
            .unwrap()
            .parse()
            .unwrap();
        let spool_dir = Path::new(&dir);
        for offset in 0..16 {
            spool::append(spool_dir, event(Claude, json!({"seq": base + offset}))).unwrap();
        }
        return;
    }
    let (_tmp, root) = temp_root();
    let state = root.join("state");
    let spool_dir = state.join("spool");
    let seen = Arc::new(Mutex::new(std::collections::BTreeSet::<u64>::new()));
    let exe = std::env::current_exe().unwrap();
    let mut children = Vec::new();
    for proc_idx in 0..3u64 {
        children.push(
            std::process::Command::new(&exe)
                .args([
                    "--exact",
                    "hooks::tests::spool_contention_across_threads_and_subprocesses",
                    "--nocapture",
                ])
                .env("VIBE_TEST_SPOOL_CHILD_DIR", &spool_dir)
                .env("VIBE_TEST_SPOOL_CHILD_BASE", (proc_idx * 16).to_string())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    std::thread::scope(|scope| {
        for thread_idx in 0..4u64 {
            let dir = &spool_dir;
            let base = 48 + thread_idx * 16;
            scope.spawn(move || {
                for offset in 0..16 {
                    spool::append(dir, event(Claude, json!({"seq": base + offset}))).unwrap();
                }
            });
        }
        let dir = &spool_dir;
        let seen_drain = seen.clone();
        scope.spawn(move || {
            for _ in 0..12 {
                spool::drain(dir, |e| {
                    let seq = e.payload["seq"].as_u64().unwrap();
                    assert!(seen_drain.lock().unwrap().insert(seq), "duplicate {seq}");
                    Ok(true)
                })
                .unwrap();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        });
        let state_ref = &state;
        let seen_srv = seen.clone();
        scope.spawn(move || {
            for _ in 0..4 {
                let mut srv = HookServer::held(state_ref.clone());
                let bag = seen_srv.clone();
                srv.attach(move |e| {
                    let seq = e.payload["seq"].as_u64().unwrap();
                    assert!(bag.lock().unwrap().insert(seq), "duplicate {seq}");
                    Ok(true)
                })
                .unwrap();
                srv.open().unwrap();
                srv.stop();
            }
        });
    });
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "child failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    spool::drain(&spool_dir, |e| {
        let seq = e.payload["seq"].as_u64().unwrap();
        assert!(seen.lock().unwrap().insert(seq), "duplicate {seq}");
        Ok(true)
    })
    .unwrap();
    let final_set = seen.lock().unwrap();
    let expected: std::collections::BTreeSet<u64> = (0..(3 + 4) * 16).collect();
    assert_eq!(*final_set, expected);
}

#[test]
fn opencode_turn_keeps_final_text() {
    let mut s = engine(OpenCode);
    let mut n = normalize::Normalizer::default();
    for (i, name) in [
        "SessionStart",
        "SessionBusy",
        "MessagePart",
        "PermissionRequest",
        "SessionIdle",
    ]
    .into_iter()
    .enumerate()
    {
        let mut v = json!({"hook_event_name":name,"sessionID":"ses_test"});
        if matches!(name, "MessagePart" | "SessionIdle") {
            v["last_assistant_message"] = json!("Build checks passed.");
        }
        assert!(
            n.ingest(&mut s, event(OpenCode, v), 100 + i as u64),
            "{name}"
        );
        let r = &s.snapshot().rows[0];
        if matches!(name, "MessagePart" | "SessionIdle") {
            assert_eq!(
                r.lead.details.last_assistant_message.as_deref(),
                Some("Build checks passed.")
            );
        }
        if name == "SessionIdle" {
            assert_eq!(r.base_state, BaseState::Done);
            assert!(r.unseen);
        }
    }
}

#[test]
fn failed_live_drains_preserve_spool_for_retry() {
    for attach_first in [true, false] {
        let (_tmp, root) = temp_root();
        let state = root.join("state");
        let dir = state.join("spool");
        let mut server = HookServer::held(state);
        if !attach_first {
            server.open().unwrap();
        }
        spool::append(&dir, event(Claude, json!({"n":1}))).unwrap();
        let path = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let bytes = fs::read(&path).unwrap();
        assert!(!bytes.is_empty());
        let fail = |_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "flush failed",
            ))
        };
        if attach_first {
            server.attach(fail).unwrap();
            assert!(server.open().is_err());
        } else {
            assert!(server.attach(fail).is_err());
        }
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let (tx, rx) = std::sync::mpsc::channel();
        server.attach(move |e| Ok(tx.send(e).is_ok())).unwrap();
        server.open().unwrap();
        assert!(rx.try_recv().unwrap().is_replay);
        assert!(fs::read(path).unwrap().is_empty());
    }
}

#[test]
fn exact_plan_rejects_drift_without_writes() {
    let d = tempfile::tempdir().unwrap();
    let p = plan_install(d.path(), &d.path().join("state"), &[Claude]);
    let before = p.preview(installer::Action::Install).unwrap();
    assert!(!d.path().join(".claude").exists());
    assert_eq!(
        before.plan_hash,
        p.preview(installer::Action::Install).unwrap().plan_hash
    );
    fs::create_dir(d.path().join(".claude")).unwrap();
    let file = d.path().join(".claude/settings.json");
    fs::write(&file, "{\"changed\": true}").unwrap();
    assert!(
        !p.apply(installer::Action::Install, &before.plan_hash)
            .unwrap()
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"changed\": true}");
    assert!(!file.with_extension("json.bak").exists());
}
