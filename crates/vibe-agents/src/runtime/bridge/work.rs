#![deny(unsafe_code)]
use super::*;
use crate::{orchestration::Engine, trust::Profile};

const CHAT: [&str; 4] = [
    "chat.plan",
    "chat.create",
    "chat.after_reset",
    "chat.maintenance",
];

pub(super) fn handles(method: &str) -> bool {
    CHAT.contains(&method)
        || method == "chat.history.delete"
        || ["orch.", "teams.", "trust."]
            .iter()
            .any(|prefix| method.starts_with(prefix))
}
impl Bridge {
    pub(super) fn configure_work(&mut self, dir: &Path, owner: &str) -> io::Result<()> {
        if !dir.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let env = ["HOME", "USERPROFILE"]
            .into_iter()
            .filter_map(|k| Some((k.to_owned(), std::env::var(k).ok()?)))
            .collect();
        let profile = Profile::from_child(&env, dir.join("workspace-trust.json"))
            .map_err(io::Error::other)?;
        // Engine owns the database basename, WAL and recovery siblings as a unit.
        let mut work = WorkApi::new(Engine::open(dir).map_err(io::Error::other)?, profile);
        work.register(&mut self.rpc).map_err(io::Error::other)?;
        for method in CHAT {
            self.rpc
                .register(
                    method,
                    Method {
                        scope: Scope::HostAdmin,
                        mobile: false,
                        streaming: false,
                        phases: vec![Phase::UnshownPlacement],
                    },
                )
                .map_err(io::Error::other)?;
        }
        work.bind(owner, "owner", true);
        self.work = Some(work);
        Ok(())
    }
    pub(super) fn work_request(&mut self, r: &Request, caller: Caller) -> Result<Value, Code> {
        if CHAT.contains(&r.method.as_str()) {
            if caller != Caller::Owner {
                return Err("forbidden");
            }
            return self.w5_call(r);
        }
        if r.method == "chat.history.delete" {
            if caller != Caller::Owner {
                return Err("forbidden");
            }
            let id = r.params["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("invalid_argument")?;
            let path = self
                .transfers
                .root
                .as_ref()
                .ok_or("offline")?
                .join("history.db");
            if !path.try_exists().map_err(|_| "storage")? {
                return Ok(json!({"removed":false}));
            }
            let mut index = crate::sessions::history::Index::open(&path, true)
                .map_err(|_| "storage")?
                .ok_or("storage")?;
            let root = r.params["workspace"]
                .as_str()
                .map(Path::new)
                .filter(|p| p.is_absolute());
            let cwd = std::env::current_dir().ok();
            let root = root.or(cwd.as_deref()).unwrap_or_else(|| Path::new("."));
            return match crate::chat::preferences::Chat::for_workspace(root)
                .delete_history(&mut index, id, r.params["confirmed"] == true)
                .map_err(|_| "storage")?
            {
                None => Ok(json!({"confirmation_required":true})),
                Some(removed) => Ok(json!({"removed":removed})),
            };
        }
        let work = self.work.as_ref().ok_or("offline")?;
        if caller == Caller::Agent {
            let (id, _) = self
                .live
                .iter()
                .find(|(_, e)| r.matches_launch(&e.token))
                .ok_or("unidentified")?;
            for key in ["from", "terminal", "terminal_handle"] {
                if r.params.get(key).is_some_and(|v| v != id) {
                    return Err("forbidden");
                }
            }
        }
        if matches!(r.method.as_str(), "trust.plan" | "trust.apply")
            && !crate::trust::allows_changes()
        {
            return Err("workspace_untrusted");
        }
        if r.method.starts_with("orch.worker_")
            || matches!(
                r.method.as_str(),
                "orch.send" | "orch.dispatch_show" | "orch.tick" | "orch.coordinator_stop"
            )
        {
            return self.worker_request(r);
        }
        work.dispatch(&self.rpc, r, &AtomicBool::new(false), |_, _| {})
    }
    // Local clients with a launch credential must never inherit the transport owner's authority.
    pub(super) fn session_request(&mut self, p: &Value) -> Result<Value, Code> {
        let token = p["token"].as_str().ok_or("unauthorized")?;
        let (id, _) = self
            .live
            .iter()
            .find(|(_, e)| e.token == token)
            .ok_or("unauthorized")?;
        let method = p["method"].as_str().ok_or("invalid_argument")?;
        if method == "identity" {
            return Ok(json!({"session":id}));
        }
        if method == "pty.roster" {
            return Ok(json!([self.live[id].row]));
        }
        if matches!(method, "delivery.observe" | "delivery.send") {
            let arg = &p["params"];
            if arg["id"] != *id
                || arg.get("release").is_some()
                || arg.get("state").is_some()
                || arg.get("cancelled").is_some()
                || arg.get("promptSettled").is_some()
                || arg.get("turnEnded").is_some()
            {
                return Err("forbidden");
            }
            return self.deliver_rpc(method, arg);
        }
        if method == "session.call" {
            return Err("forbidden");
        }
        let request = serde_json::from_value(
            json!({"id":"session","authToken":token,"method":method,"params":p["params"]}),
        )
        .map_err(|_| "invalid_argument")?;
        self.handle(&request)
    }
}
#[test]
fn worker_launch_auth_and_replay() {
    use std::sync::{Arc, Mutex};
    struct Test(Arc<Mutex<crate::term::Terminal>>);
    impl Session for Test {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }
        fn resize(&mut self, _: u16, _: u16) -> io::Result<()> {
            Ok(())
        }
        fn exited(&mut self) -> io::Result<bool> {
            Ok(false)
        }
        fn screen(&self) -> Arc<Mutex<crate::term::Terminal>> {
            self.0.clone()
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bridge::base("owner", Limit::resolve(None).unwrap()).unwrap();
    b.configure_work(dir.path(), "owner").unwrap();
    b.launch_session = |_, _, _, _, _| {
        Ok(Box::new(Test(Arc::new(Mutex::new(
            crate::term::Terminal::new(10, 2, 10),
        )))))
    };
    let request = |method: &str, params: Value| {
        serde_json::from_value(
            json!({"id":"a","method":method,"authToken":"owner","params":params}),
        )
        .unwrap()
    };
    b.handle(&request(
        "orch.run_create",
        json!({"request":"a","objective":"test"}),
    ))
    .unwrap();
    let task = b
        .handle(&request(
            "orch.task_create",
            json!({"request":"b","brief":"test"}),
        ))
        .unwrap();
    let start = request(
        "orch.worker_start",
        json!({"request":"c","item":task["item"],"cwd":dir.path(),"agent":"codex"}),
    );
    let row = b.handle(&start).unwrap();
    assert_eq!(b.handle(&start).unwrap(), row);
    let refused = b.dispatch(request("orch.send",json!({"request":"replacement","to":format!("dispatch:{}",row["dispatch"].as_str().unwrap()),"item":12,"type":"status","subject":"next"})));
    assert_eq!(refused["error"]["code"], "invalid_argument", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("worker-start --item 12"),
        "{refused}"
    );
    assert_eq!(b.live.len(), 1);
    let id = row["session"].as_str().unwrap();
    let token = b.live[id].token.clone();
    assert_eq!(
        b.session_request(&json!({"token":token,"method":"identity"}))
            .unwrap()["session"],
        id
    );
    let spoof = json!({"token":token,"method":"orch.run_list","params":{"from":"owner"}});
    assert_eq!(b.session_request(&spoof), Err("forbidden"));
    b.session_request(&json!({"token":token,"method":"orch.run_list","params":{}}))
        .unwrap();
    let question = b.session_request(&json!({"token":token,"method":"orch.ask","params":{"request":"ask-human","to":"human","question":"continue?"}})).unwrap();
    let answer = json!({"request":"answer-human","id":question["id"],"body":"yes"});
    assert_eq!(
        b.session_request(&json!({"token":token,"method":"orch.reply","params":answer})),
        Err("forbidden")
    );
    b.handle(&request("orch.reply", answer)).unwrap();
    let resolved=b.session_request(&json!({"token":token,"method":"orch.ask","params":{"resume":question["id"],"timeout_ms":0}})).unwrap();
    assert_eq!(resolved["answer"], "yes");
    let subscription = json!({"subscription":"test"});
    b.handle(&request("orch.approvals_subscribe", subscription.clone()))
        .unwrap();
    b.session_request(&json!({"token":token,"method":"orch.prompt","params":{"request":"open","dispatch":row["dispatch"],"prompt":"allow"}})).unwrap();
    b.handle(&request(
        "orch.deny",
        json!({"request":"close","dispatch":row["dispatch"],"prompt":"allow"}),
    ))
    .unwrap();
    let frames = b
        .handle(&request("orch.approvals_snapshot", subscription.clone()))
        .unwrap();
    assert_eq!(frames[1]["value"]["status"], "pending");
    assert_eq!(frames[2]["value"]["status"], "deny");
    assert_eq!(
        b.handle(&request("orch.approvals_unsubscribe", subscription))
            .unwrap()["frame"],
        "stream_end"
    );
    b.receipts = Some(dir.path().into());
    for key in ["first", "second"] {
        let held = b
            .handle(&request(
                "delivery.send",
                json!({"request":key,"id":id,"text":"held","submit":true}),
            ))
            .unwrap();
        assert_eq!(held["receipt"]["held"], "unknown");
    }
    let older = b
        .handle(&request(
            "delivery.observe",
            json!({"id":id,"request":"first"}),
        ))
        .unwrap();
    assert_eq!(older["receipt"]["requestId"], "first");
    assert_eq!(b.session_request(&json!({"token":token,"method":"delivery.observe","params":{"id":"foreign","request":"first"}})),Err("forbidden"));
    b.work.as_mut().unwrap().revoke(&token);
    assert_eq!(
        b.session_request(&json!({"token":token,"method":"orch.run_list","params":{}})),
        Err("unidentified")
    );
    let mut current = row;
    for attempt in 1..=3 {
        let session = current["session"].as_str().unwrap();
        b.host.close(session, true).unwrap();
        b.reap();
        let info = b
            .handle(&request(
                "orch.worker_show",
                json!({"dispatch":current["dispatch"]}),
            ))
            .unwrap();
        assert_eq!(info["outcome"], "failed");
        assert_eq!(info["attention"], json!(["failed"]));
        assert_eq!(
            info["observation"]["attention"],
            if attempt == 3 {
                "circuit_breaker"
            } else {
                "unexpected_exit"
            }
        );
        if attempt < 3 {
            current=b.handle(&request("orch.worker_start",json!({"request":format!("retry{attempt}"),"item":task["item"],"cwd":dir.path(),"agent":"codex"}))).unwrap();
        }
    }
}
#[test]
fn bridge_work_roundtrip() {
    // Isolate host settings without mutating process-global environment in a test.
    if std::env::var_os("VIBE_TEST_ISOLATED_HOST").is_none() {
        let host = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "runtime::bridge::work::bridge_work_roundtrip"])
            .env("VIBE_TEST_ISOLATED_HOST", "1")
            .env_remove("VIBE_AGENT_WORKSPACE_TRUST")
            .env("VIBE_SETTINGS", host.path())
            .current_dir(host.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let settings = std::env::current_dir().unwrap().join("settings.toml");
    std::fs::File::create_new(&settings).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(dir.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    b.work.as_mut().unwrap().trust.home = dir.path().canonicalize().unwrap();
    b.work.as_mut().unwrap().trust.claude_dir = None;
    #[cfg(unix)]
    {
        let disabled=b.dispatch(serde_json::from_value(json!({"id":"disabled","authToken":"owner","method":"teams.provision","params":{"request":"default","cwd":dir.path(),"shim_dir":dir.path()}})).unwrap());
        assert_eq!(disabled["error"]["code"], "teams_disabled");
        std::fs::write(&settings, "agents.agent_teams_mode='in-process'").unwrap();
        let local=b.dispatch(serde_json::from_value(json!({"id":"local","authToken":"owner","method":"teams.provision","params":{"request":"local","cwd":dir.path()}})).unwrap());
        assert_eq!(local["result"]["mode"], "in-process", "{local}");
        std::fs::create_dir_all(dir.path().join(".vibe")).unwrap();
        std::fs::write(
            dir.path().join(".vibe/settings.local.toml"),
            "agents.agent_teams_mode=\"native-panes\"",
        )
        .unwrap();
    }
    for (skip, decision) in [(false, "confirm"), (true, "spend")] {
        std::fs::write(
            &settings,
            format!("agents.accounts.skip_claude_reset_confirm={skip}"),
        )
        .unwrap();
        let reset=b.dispatch(serde_json::from_value(json!({"id":"reset","authToken":"owner","method":"accounts.reset_grant","params":{"request":format!("reset-{skip}"),"remaining":1}})).unwrap());
        assert_eq!(reset["result"]["decision"], decision, "{reset}");
    }
    for (raw, days) in [
        ("", None),
        ("0", None),
        ("-1", None),
        ("0.5", Some(1)),
        ("7.9", Some(7)),
        ("4000", Some(3650)),
    ] {
        let config = if raw.is_empty() {
            String::new()
        } else {
            format!("agents.session_history.retention_days={raw}")
        };
        std::fs::write(&settings, config).unwrap();
        assert_eq!(
            crate::sessions::history::retained_since(0),
            days.map_or(i64::MIN, |d: i64| -d * 86_400_000)
        );
    }
    for (global, repo, approve) in [
        ("ask", "pre-trust", true),
        ("ask", "agent-asks", false),
        ("do-not-touch", "pre-trust", false),
    ] {
        std::fs::write(
            &settings,
            format!("[agents]\nworkspace_trust='{global}'\nrepo.agent_workspace_trust='{repo}'"),
        )
        .unwrap();
        let prepared = crate::trust::worker("pi", dir.path());
        assert_eq!(prepared.args == ["--approve"], approve);
    }
    let blocked = b.dispatch(serde_json::from_value(json!({"id":"blocked","authToken":"owner","method":"trust.plan","params":{"workspace":dir.path()}})).unwrap());
    assert_eq!(blocked["error"]["code"], "workspace_untrusted");
    std::fs::write(&settings, "").unwrap();
    let mut call = |method: &str, mut params: Value| {
        params["request"] = json!(method);
        let result = b.dispatch(
            serde_json::from_value(
                json!({"id":"test","authToken":"owner","method":method,"params":params}),
            )
            .unwrap(),
        );
        assert_eq!(result["ok"], true, "{method}: {result}");
        result["result"].clone()
    };
    call("orch.run_create", json!({"objective":"test"}));
    let task = call("orch.task_create", json!({"brief":"test"}));
    call("orch.send", json!({"type":"status","subject":"hello"}));
    assert_eq!(
        call("orch.check", json!({}))["items"][0]["subject"],
        "hello"
    );
    let gate = call(
        "orch.gate_create",
        json!({"task":task["id"],"question":"ready?"}),
    );
    call(
        "orch.gate_resolve",
        json!({"id":gate["id"],"resolution":"yes"}),
    );
    #[cfg(unix)]
    {
        let team = call(
            "teams.provision",
            json!({"cwd":dir.path(),"shim_dir":dir.path()}),
        );
        let reply = call(
            "teams.command",
            json!({"team":team["team"],"token":team["env"]["VIBE_TEAM_TOKEN"],"pane":"%1","argv":["-V"]}),
        );
        assert_eq!(reply["exit_code"], 0);
        assert_eq!(
            call("teams.close", json!({"team":team["team"]}))["closed"],
            true
        );
    }
    let path = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir(&path).unwrap();
    let child = dir.path().canonicalize().unwrap().join("child");
    std::fs::create_dir(&child).unwrap();
    let scoped = call(
        "trust.plan",
        json!({"workspace":path,"claude_config_dir":dir.path(),"env":{"CLAUDE_CONFIG_DIR":child}}),
    );
    assert_eq!(scoped["file"], json!(child.join(".claude.json")));
    let plan = call("trust.plan", json!({"workspace":path}));
    assert_ne!(plan["file"], scoped["file"]);
    assert_eq!(
        call(
            "trust.apply",
            json!({"workspace":path,"apply":plan["plan_hash"]})
        )["applied"],
        true
    );
}

#[test]
fn owner_deletes_history_only_after_confirmation() {
    use crate::sessions::history::{Entry, Index};
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bridge::base("owner", Limit::resolve(None).unwrap()).unwrap();
    b.configure_transfer_store(dir.path()).unwrap();
    let path = dir.path().join("history.db");
    let mut index = Index::open(&path, true).unwrap().unwrap();
    index
        .put(Entry {
            id: "chat".into(),
            ..Default::default()
        })
        .unwrap();
    let call = |token: &str, confirmed: bool| {
        serde_json::from_value(json!({"id":"a","authToken":token,"method":"chat.history.delete","params":{"id":"chat","confirmed":confirmed}})).unwrap()
    };
    b.rpc.tokens.launched("child").unwrap();
    assert!(b.handle(&call("child", true)).is_err());
    assert_eq!(
        b.handle(&call("owner", false)).unwrap()["confirmation_required"],
        true
    );
    assert_eq!(b.handle(&call("owner", true)).unwrap()["removed"], true);
    assert_eq!(b.handle(&call("owner", true)).unwrap()["removed"], false);
}
