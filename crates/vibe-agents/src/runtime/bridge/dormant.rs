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
        if !matches!(method, "terminal.attach" | "terminal.preview") {
            return Err("sleeping");
        }
        let g = &self.grid;
        let size = if method == "terminal.preview" && (!p["cols"].is_null() || !p["rows"].is_null())
        {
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
        let entry = self.live.get(id).ok_or("terminal_not_found")?;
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
                transcript_path: p["transcriptPath"].as_str().map(String::from),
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
            pending_input: p["pendingInput"] == true,
        };
        let mut sleep = Hibernate::default();
        let screen = self.host.session(id).ok_or("terminal_not_found")?.screen();
        let (grid, frame, line_count) = {
            let t = screen.lock().map_err(|_| "runtime_unavailable")?;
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
        if saved
            .sleep
            .enter(|provider, _| {
                self.host
                    .attach_or_spawn(id, Intent::Interactive, true, || {
                        (self.launch_session)(provider.slug(), cwd, &token, saved.args.clone())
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
    b.launch_session = |_, _, _, args| {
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
        "terminal.create",
        "owner",
        json!({"provider":"codex","cwd":std::env::current_dir().unwrap()}),
    )["result"]["id"]
        .clone();
    for _ in 0..2 {
        assert!(
            call("terminal.list", "owner", json!({"roster":true}))["result"][0]["badge"]
                .is_string()
        );
    }
    assert_eq!(
        call("terminal.acknowledge", "owner", json!({"id":id}))["result"]["acknowledged"],
        true
    );
    assert!(call("terminal.list", "owner", json!({"roster":true}))["result"][0]["badge"].is_null());
    assert_eq!(
        call("daemon.handover", "owner", json!({}))["result"]["accepted"],
        false
    );
    assert_eq!(
        call("daemon.status", "owner", json!({}))["result"]["declined"],
        true
    );
    let p = json!({"id":id,"completed":true,"verifiedLocator":"exact"});
    assert_eq!(
        call("terminal.park", "other", p.clone())["error"]["code"],
        "forbidden"
    );
    assert_eq!(call("terminal.park", "owner", p)["result"]["lineCount"], 2);
    for method in ["terminal.attach", "terminal.preview"] {
        let r = call(method, "owner", json!({"id":id}));
        assert_eq!(r["result"]["sleeping"], true);
        assert_eq!(r["result"]["history"], "old\nrow\nlast");
    }
    for token in ["other", "owner"] {
        for en in [true, false] {
            let r = call(
                "terminal.write",
                token,
                json!({"id":id,"text":"test","en":en}),
            );
            assert_eq!(r["error"]["code"], "sleeping");
            assert_eq!(r["error"]["message"], if en { "sleeping" } else { "спит" });
        }
    }
    assert_eq!(
        call("terminal.wake", "other", json!({"id":id}))["error"]["code"],
        "forbidden"
    );
    assert_eq!(
        call("terminal.list", "owner", json!({}))["result"][0]["state"],
        "sleeping"
    );
    assert_eq!(
        call("terminal.wake", "owner", json!({"id":id}))["result"]["lineCount"],
        2
    );
    assert_eq!(
        call("terminal.attach", "owner", json!({"id":id}))["result"]["lineCount"],
        3
    );
    let path = call(
        "terminal.paste",
        "owner",
        json!({"id":id,"data":"iVBORw0KGgo=","last":true}),
    )["result"]["path"]
        .as_str()
        .unwrap()
        .to_owned();
    call("terminal.detach", "owner", json!({"id":id,"client":"ui"}));
    assert!(Path::new(&path).exists());
    call(
        "terminal.stop",
        "owner",
        json!({"ids":[id],"confirmed":true}),
    );
    assert!(!Path::new(&path).exists());
    let next = call(
        "terminal.restart",
        "owner",
        json!({"id":id,"confirmed":true}),
    )["result"]["id"]
        .clone();
    assert!(next.is_string() && id != next);
    assert!(
        call(
            "terminal.restart",
            "owner",
            json!({"id":next,"confirmed":true})
        )["result"]["id"]
            .is_string()
    );
}
