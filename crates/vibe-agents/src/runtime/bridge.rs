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
mod dormant;
use super::lifecycle::{Awake, Mode, Power};
struct Entry {
    line_count: u64,
    row: Value,
    token: String,
    size: Ownership,
    announced: bool,
    automated: bool,
    pastes: vibe_mux::daemon::pastes::Pastes,
}
pub struct Bridge {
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
            "pty.send",
            "pty.terminate",
            "pairing.admin",
        ] {
            let scope = match name {
                "pairing.admin" => Scope::PairingAdmin,
                "vibe.limit.set" => Scope::HostAdmin,
                "pty.paste" | "pty.restart" | "power.reconcile" | "pty.image" => Scope::HostAdmin,
                "service.shutdown" | "service.handover" | "automation.resume" => Scope::HostAdmin,
                _ => Scope::Workspace,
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
        self.host.reap();
        self.live.retain(|id, item| {
            if self.host.session(id).is_some() {
                true
            } else {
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
        self.update_power();
    }
    fn update_power(&mut self) {
        let _ = self
            .awake
            .reconcile(&self.power, !self.live.is_empty(), super::power::acquire);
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
        if matches!(
            r.method.as_str(),
            "terminal.park"
                | "pty.wake"
                | "pty.paste"
                | "pty.restart"
                | "power.reconcile"
                | "vibe.limit.set"
                | "pty.ack"
        ) && caller != Caller::Owner
        {
            return Err("forbidden");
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
                    json!({"stopped":stopped,"skipped":skipped,"notice":if skipped>0{dormant::exited(skipped,p["en"]==true)}else{String::new()}}),
                )
            }
            "pairing.admin" => Err("method_not_supported"),
            method => {
                let id = p["id"].as_str().ok_or("invalid_argument")?;
                if method == "vibe.pty.bind" {
                    dormant::guard(&self.host, id, p)?;
                }
                if method == "pty.restart" {
                    if p["confirmed"] != true {
                        return Err("needs_confirmation");
                    }
                    if self.live.contains_key(id) {
                        self.host.close(id, true).map_err(|_| "stop_failed")?;
                        self.reap();
                    }
                    let mut spec = self.finished.get(id).cloned().ok_or("pty_missing")?;
                    spec["client"] = p["client"].clone();
                    let row = self.launch(&spec)?;
                    if row["id"].is_string() {
                        self.finished.remove(id);
                    }
                    return Ok(row);
                }
                if method == "terminal.park" {
                    return self.park(id, p);
                }
                if method == "pty.wake" {
                    return self.wake(id);
                }
                if let Some(saved) = self.sleeping.get(id) {
                    return saved.read(method, p);
                }
                let e = self.live.get_mut(id).ok_or("pty_missing")?;
                let (s, meta) = self.host.session_with_meta(id).ok_or("pty_missing")?;
                if method == "pty.ack" {
                    e.announced = true;
                    meta.unacknowledged = false;
                    return Ok(json!({"acknowledged":true}));
                }
                if method == "pty.paste" {
                    return e.pastes.upload(p).map_err(|_| "image_unavailable");
                }
                if method == "pty.image" {
                    let (x, y): (u16, i32) = serde_json::from_value(json!([p["x"], p["y"]]))
                        .map_err(|_| "invalid_argument")?;
                    s.screen()
                        .lock()
                        .map_err(|_| "vibe_daemon_offline")?
                        .open_image(x, y)
                        .map_err(|_| "image_unavailable")?;
                    return Ok(json!({"opened":true}));
                }
                if method == "vibe.pty.label" {
                    let name = p["name"]
                        .as_str()
                        .filter(|n| {
                            !n.trim().is_empty()
                                && n.len() <= 256
                                && !n.chars().any(char::is_control)
                        })
                        .ok_or("invalid_name")?;
                    e.row["name"] = json!(name);
                    return Ok(e.row.clone());
                }
                if method == "vibe.pty.bind" || method == "pty.snapshot" {
                    let interactive = method == "vibe.pty.bind" && p["frame"] == true;
                    let process = if interactive && e.row["kind"] == "shell" {
                        s.foreground().unwrap_or_else(|_| Some("?".into()))
                    } else {
                        None
                    };
                    let screen = s.screen();
                    let mut t = screen.lock().map_err(|_| "vibe_daemon_offline")?;
                    if interactive
                        && p["client"].is_string()
                        && let Some(light) = p["light"].as_bool()
                    {
                        t.set_light_theme(light);
                    }
                    let g = t.grid();
                    let lines = e.line_count.saturating_add(t.line_count());
                    if interactive {
                        let client = p["client"].as_str().ok_or("invalid_argument")?;
                        e.announced = true;
                        meta.unacknowledged = false;
                        let frame = t.frame();
                        let used = serde_json::to_vec(&frame).map_or(usize::MAX, |v| v.len());
                        let history = t.recent_history(1_000_000usize.saturating_sub(used));
                        return Ok(
                            json!({"lineCount":lines,"image":t.image(),"frame":frame,"history":history,"wrapped":g.rows.iter().map(|r|r.wrapped).collect::<Vec<_>>(),"cols":g.cols,"rows":g.rows.len(),"process":process,"cropped":e.size.banner(client,false).is_some()}),
                        );
                    }
                    let size = if method == "pty.snapshot" {
                        dimensions(p)?
                    } else {
                        Size(g.cols as u16, g.rows.len() as u16)
                    };
                    return Ok(
                        json!({"lineCount":lines,"target":e.row,"screen":crop(g,size),"cols":g.cols,"rows":g.rows.len()}),
                    );
                }
                let client = p["client"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 128)
                    .ok_or("invalid_argument")?;
                if method == "pty.send" && !p["text"].is_string() {
                    return Err("invalid_argument");
                }
                let mut next = e.size.clone();
                let resize = if method == "pty.detach" {
                    next.detach(client)
                } else {
                    let action = if method == "pty.send" {
                        Action::Key
                    } else {
                        match p["action"].as_str() {
                            Some("place") => Action::Place,
                            Some("enter") => Action::Enter,
                            Some("take") => Action::Take,
                            _ => Action::Layout,
                        }
                    };
                    next.update(client, Surface::Interactive, action, dimensions(p)?)
                };
                if let Some(Size(w, h)) = resize {
                    s.resize(w, h).map_err(|_| "resize_failed")?
                }
                e.size = next;
                if method == "pty.send" || p["action"] == "place" {
                    e.announced = true;
                    meta.unacknowledged = false;
                }
                if method == "pty.send" {
                    let bytes = p["text"].as_str().ok_or("invalid_argument")?.as_bytes();
                    return Ok(json!({"written":s.write(bytes).map_err(|_|"write_failed")?}));
                }
                Ok(json!({"banner":e.size.banner(client,p["en"]==true)}))
            }
        }
    }
    fn launch(&mut self, p: &Value) -> Result<Value, Code> {
        let provider = p["provider"].as_str().ok_or("invalid_argument")?;
        let cwd = Path::new(p["cwd"].as_str().ok_or("invalid_argument")?);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err("invalid_directory");
        }
        let shell = matches!(
            provider,
            "shell" | "sh" | "bash" | "zsh" | "fish" | "pwsh" | "cmd"
        );
        if !shell && !crate::Tier1Agent::ALL.iter().any(|a| a.slug() == provider) {
            return Err("unknown_provider");
        }
        let id = nonce().map_err(|_| "entropy_unavailable")?;
        let token = nonce().map_err(|_| "entropy_unavailable")?;
        let intent = if p["automated"] == true {
            Intent::Automation
        } else {
            Intent::Interactive
        };
        let title = p["name"].as_str().unwrap_or(provider);
        if title.len() > 256 || title.chars().any(char::is_control) {
            return Err("invalid_name");
        }
        self.rpc.tokens.launched(&token)?;
        let service = self.host.service_identity.clone();
        if let Err(err) = self.host.attach_or_spawn(&id, intent, !shell, || {
            (self.launch_session)(
                provider,
                cwd,
                &token,
                vec![],
                PaneContext {
                    service: &service,
                    pane: &id,
                },
            )
        }) {
            self.rpc.tokens.revoke(&token);
            return match err {
                LaunchError::Refused(Refusal::Deferred(msg)) => {
                    Ok(json!({"deferred":true,"message":msg}))
                }
                LaunchError::Refused(Refusal::Full(msg)) => {
                    Ok(json!({"refused":true,"message":msg}))
                }
                _ => Err("launch_failed"),
            };
        }
        dormant::set_meta(&mut self.host, &id, shell, p);
        let started_at = std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_secs();
        let row = json!({"id":id,"startedAt":started_at,"provider":provider,"name":title,"cwd":cwd,"external":p["client"].is_null(),"kind":if shell{"shell"}else{"agent"},"kindRu":if shell{"оболочка"}else{"агент"}});
        self.live.insert(
            id,
            Entry {
                row: row.clone(),
                line_count: 0,
                token,
                size: Ownership::default(),
                automated: p["automated"] == true,
                pastes: Default::default(),
                announced: !p["client"].is_null(),
            },
        );
        Ok(row)
    }
}
fn dimensions(p: &Value) -> Result<Size, Code> {
    let [w, h]: [u16; 2] =
        serde_json::from_value(json!([p["cols"], p["rows"]])).map_err(|_| "invalid_argument")?;
    if w == 0 || h == 0 || usize::from(w) * usize::from(h) > 250_000 {
        return Err("invalid_argument");
    }
    Ok(Size(w, h))
}
fn spawn(
    provider: &str,
    cwd: &Path,
    token: &str,
    args: Vec<String>,
    context: PaneContext,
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
        let spec = LaunchSpec {
            program: exe.to_str().ok_or(io::ErrorKind::InvalidInput)?.into(),
            args,
            env: context.environment(),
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
        Ok(Box::new(
            TerminalExecutor { scrollback: 2000 }
                .open(spec)
                .map_err(io::Error::other)?,
        ))
    }
    #[cfg(windows)]
    {
        let _ = token;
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
