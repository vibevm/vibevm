#![deny(unsafe_code)]
use super::*;
use crate::{
    Tier1Agent,
    catalog::launch::{Resume, resume},
    runtime::lifecycle::{Candidate, Hibernate},
};

pub(super) struct Saved {
    row: Value,
    sleep: Hibernate,
    args: Vec<String>,
    frame: String,
    grid: crate::term::Grid,
    line_count: u64,
}
impl Saved {
    pub(super) fn row(&self, p: &Value) -> Value {
        let mut row = self.row.clone();
        row["sleeping"] = json!(true);
        row["state"] = json!("sleeping");
        row["badge"] = json!(if p["en"] == true {
            "sleeping"
        } else {
            "спит"
        });
        row["lineCount"] = json!(self.line_count);
        row
    }
    pub(super) fn read(&self, method: &str, p: &Value) -> Result<Value, Code> {
        if !matches!(method, "vibe.pty.bind" | "pty.snapshot") {
            return Err("sleeping");
        }
        let g = &self.grid;
        let size = if method == "pty.snapshot" && (!p["cols"].is_null() || !p["rows"].is_null()) {
            dimensions(p)?
        } else {
            Size(g.cols as u16, g.rows.len() as u16)
        };
        let notice = if p["en"] == true {
            "Agent sleeping · Enter — wake and resume session"
        } else {
            self.sleep.notice().unwrap_or_default()
        };
        Ok(
            json!({"target":self.row(p),"sleeping":true,"lineCount":self.line_count,"notice":notice,"history":g.clean_copy(),"frame":self.frame,"screen":crop(g,size),"cols":g.cols,"rows":g.rows.len()}),
        )
    }
}
impl Bridge {
    pub(super) fn park(&mut self, id: &str, p: &Value) -> Result<Value, Code> {
        let entry = self.live.get(id).ok_or("pty_missing")?;
        let provider = Tier1Agent::ALL
            .into_iter()
            .find(|a| entry.row["provider"] == a.slug())
            .ok_or("not_resumable")?;
        let locator = p["verifiedLocator"].as_str().ok_or("not_resumable")?;
        let mut args = vec![];
        resume(
            provider,
            &Resume {
                session_key: if provider == Tier1Agent::Agy {
                    "conversation_id"
                } else {
                    "session_id"
                }
                .into(),
                session_id: locator.into(),
                owner_verified: true,
                transcript_path: p["history_file"].as_str().map(String::from),
                ..Default::default()
            },
            false,
            &mut args,
        )
        .map_err(|_| "not_resumable")?;
        let candidate = Candidate {
            provider,
            verified_locator: locator.into(),
            completed: p["completed"] == true,
            idle: Default::default(),
            attached: entry.size.attached(),
            running_command: p["runningCommand"] == true,
            pending_input: p["queued_input"] == true,
        };
        let mut sleep = Hibernate::default();
        let screen = self.host.session(id).ok_or("pty_missing")?.screen();
        let (grid, frame, line_count) = {
            let t = screen.lock().map_err(|_| "vibe_daemon_offline")?;
            (
                t.grid().clone(),
                t.frame(),
                entry.line_count.saturating_add(t.line_count()),
            )
        };
        if !sleep
            .park_now(
                &candidate,
                || self.host.close(id, true).map_err(io::Error::other),
                || {},
            )
            .map_err(|_| "stop_failed")?
        {
            return Err("not_resumable");
        }
        let entry = self.live.remove(id).unwrap();
        self.rpc.tokens.revoke(&entry.token);
        let saved = Saved {
            row: entry.row,
            sleep,
            args,
            frame,
            grid,
            line_count,
        };
        let row = saved.row(p);
        self.sleeping.insert(id.into(), saved);
        Ok(row)
    }
    pub(super) fn wake(&mut self, id: &str) -> Result<Value, Code> {
        let saved = self.sleeping.get_mut(id).ok_or("not_sleeping")?;
        let cwd = Path::new(saved.row["cwd"].as_str().ok_or("invalid_directory")?);
        let token = nonce().map_err(|_| "entropy_unavailable")?;
        self.rpc.tokens.launched(&token)?;
        let service = self.host.service_identity.clone();
        if saved
            .sleep
            .enter(|provider, _| {
                self.host
                    .attach_or_spawn(id, Intent::Interactive, true, || {
                        (self.launch_session)(
                            provider.slug(),
                            cwd,
                            &token,
                            saved.args.clone(),
                            PaneContext {
                                service: &service,
                                pane: id,
                            },
                        )
                    })
                    .map_err(|_| io::Error::other("resume failed"))?;
                Ok(())
            })
            .is_err()
        {
            self.rpc.tokens.revoke(&token);
            return Err("launch_failed");
        }
        let saved = self.sleeping.remove(id).unwrap();
        let mut row = saved.row;
        row["sleeping"] = json!(false);
        row["lineCount"] = json!(saved.line_count);
        self.live.insert(
            id.into(),
            Entry {
                row: row.clone(),
                token,
                size: Default::default(),
                announced: true,
                automated: false,
                pastes: Default::default(),
                line_count: saved.line_count,
            },
        );
        Ok(row)
    }
}
#[test]
fn only_manual_wake() {
    use std::sync::{Arc, Mutex};
    struct Test(Arc<Mutex<crate::term::Terminal>>);
    impl Session for Test {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!()
        }
        fn resize(&mut self, _: u16, _: u16) -> io::Result<()> {
            panic!()
        }
        fn exited(&mut self) -> io::Result<bool> {
            Ok(false)
        }
        fn screen(&self) -> Arc<Mutex<crate::term::Terminal>> {
            self.0.clone()
        }
    }
    let mut b = Bridge::new("owner", Limit::resolve(None).unwrap()).unwrap();
    b.rpc.tokens.launched("other").unwrap();
    b.launch_session = |_, _, _, args, _| {
        let mut t = crate::term::Terminal::new(10, 2, 10);
        if args.is_empty() {
            t.feed(b"old\r\nrow\r\nlast");
        } else {
            assert_eq!(args, ["resume", "exact"]);
            t.feed(b"new\r\n");
        }
        Ok(Box::new(Test(Arc::new(Mutex::new(t)))))
    };
    let mut call = |method: &str, token: &str, params: Value| {
        b.dispatch(
            serde_json::from_value(
                json!({"id":"a","method":method,"authToken":token,"params":params}),
            )
            .unwrap(),
        )
    };
    let id = call(
        "pty.open",
        "owner",
        json!({"provider":"codex","cwd":std::env::current_dir().unwrap()}),
    )["result"]["id"]
        .clone();
    let open = json!({"provider":"codex","cwd":std::env::current_dir().unwrap()});
    assert!(call("vibe.limit.set", "other", json!({"count":1}))["error"].is_object());
    assert_eq!(
        call("vibe.limit.set", "owner", json!({"count":1}))["result"]["ceiling"],
        1
    );
    assert_eq!(
        call("pty.open", "owner", open.clone())["result"]["refused"],
        true
    );
    assert_eq!(
        call("vibe.limit.set", "owner", json!({"count":2}))["result"]["ceiling"],
        2
    );
    let extra = call("pty.open", "owner", open)["result"]["id"].clone();
    assert!(extra.is_string());
    call(
        "pty.terminate",
        "owner",
        json!({"ids":[extra],"confirmed":true}),
    );
    for _ in 0..2 {
        assert!(
            call("pty.roster", "owner", json!({"roster":true}))["result"][0]["badge"].is_string()
        );
    }
    assert_eq!(
        call("pty.ack", "owner", json!({"id":id}))["result"]["acknowledged"],
        true
    );
    assert!(call("pty.roster", "owner", json!({"roster":true}))["result"][0]["badge"].is_null());
    assert_eq!(
        call("service.handover", "owner", json!({}))["result"]["accepted"],
        false
    );
    assert_eq!(
        call("service.health", "owner", json!({}))["result"]["declined"],
        true
    );
    let p = json!({"id":id,"completed":true,"verifiedLocator":"exact"});
    assert_eq!(
        call("terminal.park", "other", p.clone())["error"]["code"],
        "forbidden"
    );
    assert_eq!(call("terminal.park", "owner", p)["result"]["lineCount"], 2);
    for method in ["vibe.pty.bind", "pty.snapshot"] {
        let r = call(method, "owner", json!({"id":id}));
        assert_eq!(r["result"]["sleeping"], true);
        assert_eq!(r["result"]["history"], "old\nrow\nlast");
    }
    for token in ["other", "owner"] {
        for en in [true, false] {
            let r = call("pty.send", token, json!({"id":id,"text":"test","en":en}));
            assert_eq!(r["error"]["code"], "sleeping");
            assert_eq!(r["error"]["message"], if en { "sleeping" } else { "спит" });
        }
    }
    assert_eq!(
        call("pty.wake", "other", json!({"id":id}))["error"]["code"],
        "forbidden"
    );
    assert_eq!(
        call("pty.roster", "owner", json!({}))["result"][0]["state"],
        "sleeping"
    );
    assert_eq!(
        call("pty.wake", "owner", json!({"id":id}))["result"]["lineCount"],
        2
    );
    assert_eq!(
        call("vibe.pty.bind", "owner", json!({"id":id}))["result"]["lineCount"],
        3
    );
    let path = call(
        "pty.paste",
        "owner",
        json!({"id":id,"data":"iVBORw0KGgo=","last":true}),
    )["result"]["path"]
        .as_str()
        .unwrap()
        .to_owned();
    call("pty.detach", "owner", json!({"id":id,"client":"ui"}));
    assert!(Path::new(&path).exists());
    call(
        "pty.terminate",
        "owner",
        json!({"ids":[id],"confirmed":true}),
    );
    assert!(!Path::new(&path).exists());
    let next =
        call("pty.restart", "owner", json!({"id":id,"confirmed":true}))["result"]["id"].clone();
    assert!(next.is_string() && id != next);
    assert!(
        call("pty.restart", "owner", json!({"id":next,"confirmed":true}))["result"]["id"]
            .is_string()
    );
}

pub(super) fn guard(host: &Daemon, id: &str, p: &Value) -> Result<(), Code> {
    if let (Some(parent), Some(pane)) = (p["parent_id"].as_str(), p["pane"].as_str()) {
        host.check_attach(id, parent, pane)?;
    }
    Ok(())
}
pub(super) fn set_meta(host: &mut Daemon, id: &str, shell: bool, p: &Value) {
    use crate::daemon::SessionOrigin;
    if let Some(meta) = host.meta_mut(id) {
        meta.kind = if shell { "shell" } else { "agent" }.into();
        meta.unacknowledged = p["client"].is_null();
        meta.origin = if meta.unacknowledged {
            SessionOrigin::Cli
        } else {
            SessionOrigin::Tui
        };
    }
}

pub(super) fn exited(n: usize, en: bool) -> String {
    let tail = if en {
        if n == 1 {
            "agent already exited"
        } else {
            "agents already exited"
        }
    } else {
        match (n % 10, n % 100) {
            (_, 11..=14) => "агентов уже завершились",
            (1, _) => "агент уже завершился",
            (2..=4, _) => "агента уже завершились",
            _ => "агентов уже завершились",
        }
    };
    format!("{n} {tail}")
}
