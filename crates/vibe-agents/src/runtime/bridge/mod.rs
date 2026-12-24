#![deny(unsafe_code)]
use super::panes::*;
use crate::{
    daemon::{
        Session,
        admission::{Intent, Limit, Refusal},
        service::{DECLINED, Daemon, LaunchError},
    },
    state_api::rpc::*,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io, path::Path, sync::atomic::AtomicBool, time::Instant};
use vibe_mux::daemon::spawn::PaneContext;
pub(super) use vibe_mux::nonce;
mod delivery;
mod dormant;
mod signals;
mod transfers;
use super::lifecycle::{Awake, Mode, Power};
struct Entry {
    mail: delivery::Mailbox,
    signals: signals::Signals,
    line_count: u64,
    row: Value,
    token: String,
    size: Ownership,
    announced: bool,
    automated: bool,
    pastes: vibe_mux::daemon::pastes::Pastes,
}
pub struct Bridge {
    service: Option<crate::AgentsService>,
    ticked: Instant,
    pub(super) receipts: Option<std::path::PathBuf>,
    transfers: transfers::Transfers,
    consent: super::osc52::Settings,
    rpc: Dispatcher,
    declined: bool,
    awake: Awake,
    power: Power,
    finished: BTreeMap<String, Value>,
    host: Daemon,
    live: BTreeMap<String, Entry>,
    sleeping: BTreeMap<String, dormant::Saved>,
    launch_session: fn(&str, &Path, &str, Vec<String>, PaneContext) -> io::Result<Box<dyn Session>>,
    pub(super) stopping: bool,
}
impl Bridge {
    pub fn new_with_state(dir: &Path, owner: &str, limit: Limit) -> io::Result<Self> {
        let mut b = Self::new(owner, limit)?;
        let mut service = crate::AgentsService::held(dir.into(), [])?;
        service.open()?;
        b.service = Some(service);
        Ok(b)
    }
    pub fn new(owner: &str, limit: Limit) -> io::Result<Self> {
        if let Some(msg) = limit.configuration_warning() {
            eprintln!("{msg}");
        }
        let mut rpc = Dispatcher::default();
        rpc.runtime_id = nonce()?;
        rpc.source_id = Some("local".into());
        rpc.tokens
            .register(owner, Caller::Owner)
            .map_err(io::Error::other)?;
        for name in [
            "delivery.send",
            "delivery.observe",
            "delivery.queue.list",
            "delivery.queue.edit",
            "delivery.queue.remove",
            "delivery.queue.reorder",
            "artifacts.grant",
            "artifacts.read",
            "artifacts.write",
            "karman.list",
            "karman.push",
            "karman.pin",
            "karman.delete",
            "presets.list",
            "presets.upsert",
            "presets.delete",
            "service.health",
            "vibe.limit.set",
            "service.shutdown",
            "service.handover",
            "automation.resume",
            "pty.open",
            "pty.paste",
            "pty.restart",
            "power.reconcile",
            "terminal.park",
            "pty.wake",
            "pty.roster",
            "vibe.pty.bind",
            "pty.ack",
            "pty.snapshot",
            "pty.geometry",
            "pty.detach",
            "pty.image",
            "vibe.pty.label",
            "pty.osc52.poll",
            "pty.osc52.decide",
            "pty.search",
            "pty.links",
            "pty.send_exit_chord",
            "pty.send",
            "pty.terminate",
            "pairing.admin",
        ] {
            let scope = match name {
                "pairing.admin" => Scope::PairingAdmin,
                "pty.send"
                | "pty.snapshot"
                | "vibe.pty.bind"
                | "vibe.pty.label"
                | "pty.geometry"
                | "pty.detach"
                | "pty.search"
                | "pty.links"
                | "pty.send_exit_chord" => Scope::Workspace,
                _ => Scope::HostAdmin,
            };
            rpc.register(
                name,
                Method {
                    scope,
                    mobile: false,
                    streaming: false,
                    phases: vec![Phase::UnshownPlacement],
                },
            )
            .map_err(io::Error::other)?;
        }
        rpc.gates.open(Phase::Accounts);
        rpc.gates.open(Phase::UnshownPlacement);
        Ok(Self {
            service: None,
            ticked: Instant::now(),
            receipts: None,
            transfers: Default::default(),
            consent: Default::default(),
            rpc,
            declined: false,
            awake: Default::default(),
            power: Default::default(),
            finished: Default::default(),
            host: Daemon::configured(Instant::now(), limit, crate::daemon::service::config()),
            live: BTreeMap::new(),
            sleeping: BTreeMap::new(),
            launch_session: spawn,
            stopping: false,
        })
    }
    pub fn reap(&mut self) {
        let tick = self.ticked.elapsed().as_secs() >= 1;
        if tick {
            self.ticked = Instant::now();
        }
        self.drain_signals(tick);
        self.host.reap();
        self.live.retain(|id, item| {
            if self.host.session(id).is_some() {
                true
            } else {
                if item.row["kind"] == "agent"
                    && let Some(service) = &self.service
                {
                    let code = item.signals.exit_code();
                    if service
                        .update(|e, now| {
                            e.exit(
                                &id.as_str().into(),
                                crate::status::ExitContext {
                                    code,
                                    ..Default::default()
                                },
                                now,
                            )
                        })
                        .is_err()
                    {
                        return true;
                    }
                }
                item.mail.rescue(id, &mut self.transfers.pocket);
                self.rpc.tokens.revoke(&item.token);
                if self.finished.len() >= 256 {
                    self.finished.pop_first();
                }
                let mut row = item.row.clone();
                row["automated"] = json!(item.automated);
                self.finished.insert(id.clone(), row);
                false
            }
        });
        if tick && let Some(service) = &self.service {
            if let Err(e) = service.tick() {
                eprintln!("agent tick: {e}");
            }
            let _ = service.deliveries();
        }
        self.update_power();
    }
    fn working(&self) -> bool {
        self.service.as_ref().is_some_and(|s| {
            self.live
                .iter()
                .any(|(id, e)| e.row["kind"] == "agent" && s.working(id))
        })
    }
    fn update_power(&mut self) {
        let _ = self
            .awake
            .reconcile(&self.power, self.working(), super::power::acquire);
    }
    pub fn dispatch(&mut self, r: Request) -> Value {
        let result = self.handle(&r);
        self.update_power();
        let mut response = reply(&r.id, &self.rpc.runtime_id, result, false);
        if response["error"]["code"] == "sleeping" && r.params["en"] != true {
            response["error"]["message"] = json!("спит");
        }
        response
    }
    fn handle(&mut self, r: &Request) -> Result<Value, Code> {
        self.reap();
        let caller = self.rpc.admit(
            r,
            false,
            false,
            &AtomicBool::new(false),
            |_| true,
            |_, _| {},
        )?;
        if caller != Caller::Owner && self.rpc.scope(&r.method) != Some(Scope::Workspace) {
            return Err("forbidden");
        }
        if caller == Caller::Agent
            && !r.params["id"]
                .as_str()
                .and_then(|id| self.live.get(id))
                .is_some_and(|entry| r.matches_launch(&entry.token))
        {
            return Err("forbidden");
        }
        if r.method.starts_with("delivery.") {
            return self.deliver_rpc(&r.method, &r.params);
        }
        if ["artifacts.", "karman.", "presets."]
            .iter()
            .any(|prefix| r.method.starts_with(prefix))
        {
            return self.transfers.call(&r.method, &r.params, &self.live);
        }
        let p = &r.params;
        let n = self.live.len();
        let limit = self.host.admission.limit;
        match r.method.as_str() {
            "power.reconcile" => {
                self.power.mode = match p["mode"].as_u64() {
                    Some(1) => Mode::WhileWorking,
                    Some(2) => Mode::Always,
                    _ => Mode::Off,
                };
                self.power.prevent_display_sleep = p["display"] == true;
                self.update_power();
                Ok(json!({"badge":self.awake.badge(p["en"]==true)}))
            }
            "vibe.limit.set" => {
                let count = p["count"]
                    .as_u64()
                    .filter(|n| (1..=4096).contains(n))
                    .ok_or("invalid_limit")?;
                if limit.editable {
                    self.host.admission.limit.count = count as usize;
                    if limit.source != "default-invalid" {
                        self.host.admission.limit.source = "settings";
                    }
                }
                Ok(json!({"ceiling":self.host.admission.limit.count}))
            }
            "service.health" => Ok(
                json!({"running":true,"declined":self.declined,"pid":std::process::id(),"count":n,"ceiling":limit.count,"source":limit.source,"warning":limit.warning(n),"paused":self.host.admission.paused(),"recovery":"healthy"}),
            ),
            "service.shutdown" => {
                if n != 0 {
                    return Err("stop_live_sessions_first");
                }
                self.stopping = true;
                Ok(json!({"running":false}))
            }
            "service.handover" => {
                self.declined = true;
                Ok(json!({"accepted":false,"notice":DECLINED,"count":n}))
            }
            "automation.resume" => {
                Ok(json!({"previous":self.host.admission.resume(),"paused":false}))
            }
            "pty.roster" => {
                let mut rows = vec![];
                for e in self.live.values_mut() {
                    let mut row = e.row.clone();
                    if p["roster"] == true && !e.announced {
                        row["badge"] = json!(if p["en"] == true {
                            "started outside vibevm"
                        } else {
                            "запущен вне vibevm"
                        });
                    }
                    rows.push(row)
                }
                rows.extend(self.sleeping.values().map(|s| s.row(p)));
                Ok(json!(rows))
            }
            "pty.open" => self.launch(p),
            "pty.terminate" => {
                let ids: Vec<String> =
                    serde_json::from_value(p["ids"].clone()).map_err(|_| "invalid_argument")?;
                if p["confirmed"] != true {
                    return Err("needs_confirmation");
                }
                if ids.len() > 4096
                    || ids.iter().collect::<std::collections::BTreeSet<_>>().len() != ids.len()
                {
                    return Err("invalid_argument");
                }
                let mut skipped = 0;
                let mut stopped = 0;
                for id in ids {
                    self.reap();
                    if !self.live.contains_key(&id) {
                        skipped += 1;
                        continue;
                    }
                    if p["only_when_idle"] == true
                        && self
                            .host
                            .session(&id)
                            .ok_or("pty_missing")?
                            .foreground()
                            .map_err(|_| "unverifiable")?
                            .is_some()
                    {
                        return Err("command_running");
                    }
                    self.host.close(&id, true).map_err(|_| "stop_failed")?;
                    stopped += 1
                }
                self.reap();
                Ok(
                    json!({"stopped":stopped,"skipped":skipped,"notice":if skipped>0{rpc_pty::exited(skipped,p["en"]==true)}else{String::new()}}),
                )
            }
            "pairing.admin" => Err("method_not_supported"),
            "pty.osc52.poll" | "pty.osc52.decide" => self.signal_rpc(&r.method, p),
            "pty.send" if caller == Caller::Owner && p["human"] == true => {
                let before = Instant::now();
                let response = self.rpc_pty("pty.send", p)?;
                if response["written"].as_u64().unwrap_or(0) > 0
                    && let Some(entry) = p["id"].as_str().and_then(|id| self.live.get_mut(id))
                {
                    entry.signals.human(before);
                }
                Ok(response)
            }
            method => self.rpc_pty(method, p),
        }
    }
}
mod rpc_pty;
fn spawn(
    provider: &str,
    cwd: &Path,
    token: &str,
    args: Vec<String>,
    context: PaneContext,
) -> io::Result<Box<dyn Session>> {
    spawn_agent(
        provider,
        cwd,
        token,
        args,
        context,
        Default::default(),
        Default::default(),
    )
}
fn spawn_agent(
    provider: &str,
    cwd: &Path,
    token: &str,
    args: Vec<String>,
    context: PaneContext,
    mut env: BTreeMap<String, String>,
    exit: signals::Exit,
) -> io::Result<Box<dyn Session>> {
    let name = if provider == "shell" {
        if cfg!(windows) { "cmd" } else { "sh" }
    } else {
        provider
    };
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(&file))
        .find(|p| p.is_file())
        .ok_or(io::ErrorKind::NotFound)?;
    #[cfg(unix)]
    {
        use crate::{daemon::launch::TerminalExecutor, launch_seam::*};
        let keys = [
            "PATH",
            "HOME",
            "USER",
            "SHELL",
            "TMPDIR",
            "LANG",
            "LC_ALL",
            "XDG_CONFIG_HOME",
            "XDG_RUNTIME_DIR",
            "SSH_AUTH_SOCK",
            "HTTPS_PROXY",
            "HTTP_PROXY",
            "NO_PROXY",
            "https_proxy",
            "http_proxy",
            "no_proxy",
        ];
        if crate::Tier1Agent::from_app(provider).is_some() {
            env.insert("VIBE_PANE_KEY".into(), context.pane.into());
            env.insert("VIBE_LAUNCH_TOKEN".into(), token.into());
        }
        env.extend(context.environment());
        let spec = LaunchSpec {
            program: exe.to_str().ok_or(io::ErrorKind::InvalidInput)?.into(),
            args,
            env,
            policy: EnvPolicy::AllowList(keys.into_iter().map(String::from).collect()),
            cwd: cwd.into(),
            launch_token: token.into(),
            host_target: "local".into(),
            prompt: PromptChannel::None,
            stdio: StdioMode::Pty {
                rows: 24,
                cols: 80,
                encoding: "utf-8".into(),
            },
        };
        Ok(Box::new(signals::Tracked(
            TerminalExecutor { scrollback: 2000 }
                .open(spec)
                .map_err(io::Error::other)?,
            exit,
        )))
    }
    #[cfg(windows)]
    {
        let _ = (token, &mut env, exit);
        let mut line = format!("\"{}\"", exe.display());
        for arg in args {
            if arg.contains('"') || arg.ends_with('\\') {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            line.push_str(&format!(" \"{arg}\""));
        }
        Ok(Box::new(crate::daemon::windows::Pty::configured(
            &exe,
            &line,
            80,
            24,
            2000,
            Some(cwd),
            crate::osc7501::terminal_config(),
            Some(context),
        )?))
    }
}

#[test]
fn authorization_and_stale_stop() {
    let mut b = Bridge::new("owner", Limit::resolve(None).unwrap()).unwrap();
    b.rpc.tokens.launched("child").unwrap();
    let call = |method: &str, token: &str, params: Value| {
        serde_json::from_value(
            json!({"id":"a","method":method,"authToken":token,"params":params,"caller":"owner"}),
        )
        .unwrap()
    };
    assert_eq!(
        b.handle(&call("pairing.admin", "child", json!({}))),
        Err("forbidden")
    );
    assert_eq!(
        b.handle(&call("service.shutdown", "unknown", json!({}))),
        Err("unauthorized")
    );
    assert!(!b.stopping);
    assert_eq!(
        b.handle(&call(
            "pty.terminate",
            "owner",
            json!({"ids":["gone","gone2"],"confirmed":true})
        ))
        .unwrap()["notice"],
        "2 агента уже завершились"
    );
}
fn dimensions(p: &Value) -> Result<Size, Code> {
    let [w, h]: [u16; 2] =
        serde_json::from_value(json!([p["cols"], p["rows"]])).map_err(|_| "invalid_argument")?;
    if w == 0 || h == 0 || usize::from(w) * usize::from(h) > 250_000 {
        return Err("invalid_argument");
    }
    Ok(Size(w, h))
}

#[test]
fn launched_agent_is_confined_to_its_live_pane() {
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
    b.launch_session = |_, _, _, _, _| {
        Ok(Box::new(Test(Arc::new(Mutex::new(
            crate::term::Terminal::new(10, 2, 10),
        )))))
    };
    let open = json!({"provider":"codex","cwd":std::env::current_dir().unwrap()});
    let own = b.launch(&open).unwrap()["id"].clone();
    let other = b.launch(&open).unwrap()["id"].clone();
    let token = b.live[own.as_str().unwrap()].token.clone();
    let request = |method: &str, id: &Value| {
        serde_json::from_value(json!({
            "id":"test", "method":method, "authToken":token, "caller":"owner",
            "params":{"id":id,"ids":[other],"confirmed":true,"text":"test","human":true,"cols":10,"rows":2}
        }))
        .unwrap()
    };
    for method in [
        "service.shutdown",
        "service.handover",
        "automation.resume",
        "pty.terminate",
        "vibe.limit.set",
        "power.reconcile",
        "pty.paste",
        "pty.restart",
        "terminal.park",
        "pty.wake",
        "pty.ack",
        "pty.image",
        "pairing.admin",
        "pty.open",
        "pty.roster",
        "service.health",
        "pty.osc52.poll",
        "pty.osc52.decide",
        "delivery.send",
        "delivery.observe",
        "delivery.queue.list",
        "delivery.queue.edit",
        "delivery.queue.remove",
        "delivery.queue.reorder",
        "artifacts.grant",
        "artifacts.read",
        "artifacts.write",
        "karman.list",
        "karman.push",
        "karman.pin",
        "karman.delete",
        "presets.list",
        "presets.upsert",
        "presets.delete",
    ] {
        assert_eq!(
            b.handle(&request(method, &own)),
            Err("forbidden"),
            "{method}"
        );
    }
    for method in [
        "pty.terminate",
        "pty.send",
        "pty.snapshot",
        "vibe.pty.bind",
        "vibe.pty.label",
        "pty.geometry",
        "pty.detach",
        "pty.search",
        "pty.links",
        "pty.send_exit_chord",
    ] {
        assert_eq!(
            b.handle(&request(method, &other)),
            Err("forbidden"),
            "{method}"
        );
    }
    assert!(b.handle(&request("pty.snapshot", &own)).is_ok());
    assert!(!b.stopping && !b.declined);
    for id in [&own, &other] {
        assert!(b.host.session(id.as_str().unwrap()).is_some());
    }
}
