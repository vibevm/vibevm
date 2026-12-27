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
mod methods;
mod signals;
mod stream;
mod transfers;
mod w5;
mod w9_w10;
mod work;
mod worker_host;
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
type SessionLauncher =
    fn(&str, &Path, &str, Vec<String>, PaneContext) -> io::Result<Box<dyn Session>>;
pub struct Bridge {
    service: Option<crate::AgentsService>,
    started: Instant,
    epoch_ms: u64,
    ticked: Instant,
    pub(super) receipts: Option<std::path::PathBuf>,
    transfers: transfers::Transfers,
    stops: crate::delivery::holds::TurnStopRegister,
    structured_transport: Option<delivery::StructuredTransport>,
    consent: super::osc52::Settings,
    rpc: Dispatcher,
    extensions: Option<w9_w10::State>,
    w5: Option<w5::State>,
    work: Option<WorkApi>,
    identities: BTreeMap<String, tempfile::NamedTempFile>,
    snapshots: BTreeMap<String, tempfile::NamedTempFile>,
    declined: bool,
    skipped_while_paused: usize,
    awake: Awake,
    power: Power,
    finished: BTreeMap<String, Value>,
    host: Daemon,
    live: BTreeMap<String, Entry>,
    sleeping: BTreeMap<String, dormant::Saved>,
    launch_session: SessionLauncher,
    pub(super) stopping: bool,
}
impl Bridge {
    fn launch_session_is_native(&self) -> bool {
        // Only unit tests substitute a fake session without a PTY.
        #[cfg(test)]
        if !std::ptr::fn_addr_eq(self.launch_session, spawn as SessionLauncher) {
            return false;
        }
        true
    }
    pub fn new_with_state(dir: &Path, owner: &str, limit: Limit) -> io::Result<Self> {
        let mut b = Self::base(owner, limit)?;
        b.configure_work(dir, owner)?;
        b.receipts = Some(dir.into());
        let mut service = crate::AgentsService::held(dir.into(), [])?;
        service.open()?;
        b.service = Some(service);
        b.configure_transfer_store(dir)?;
        b.extensions = Some(w9_w10::State::open(dir)?);
        b.w5 = Some(w5::State::open(dir)?);
        Ok(b)
    }
    pub fn set_structured_transport(
        &mut self,
        transport: impl FnMut(&str, &crate::delivery::Request) -> Result<(), crate::delivery::Refusal>
        + Send
        + 'static,
    ) {
        self.structured_transport = Some(Box::new(transport));
    }
    pub(super) fn now_ms(&self) -> u64 {
        self.epoch_ms
            .saturating_add(self.started.elapsed().as_millis() as u64)
    }
    pub(super) fn arm_turn_stop(&mut self, id: &str) {
        let now = self.now_ms();
        let rec = self
            .service
            .as_ref()
            .and_then(|s| s.update(|e, _| e.get(&id.into()).cloned()).ok())
            .flatten();
        let service_turn = rec
            .as_ref()
            .and_then(|r| r.turn_id.as_ref())
            .map(|t| t.0.clone());
        let active_service_turn = rec
            .as_ref()
            .filter(|r| {
                !r.ended
                    && r.source.is_some()
                    && !matches!(
                        r.attention_state,
                        crate::AttentionState::Idle
                            | crate::AttentionState::Review
                            | crate::AttentionState::Exited
                            | crate::AttentionState::Failed
                    )
            })
            .map(|r| {
                r.turn_id
                    .as_ref()
                    .map_or_else(|| "active".into(), |t| t.0.clone())
            });
        let Some(entry) = self.live.get_mut(id) else {
            return;
        };
        entry.mail.armed_service_turn = active_service_turn;
        let turn = match service_turn {
            Some(t) => format!("{}:{t}", entry.mail.turn_seq),
            None => format!("turn-{}", entry.mail.turn_seq),
        };
        let _ = self.stops.arm(id, &turn, id, now);
    }
    pub(super) fn clear_turn_stop(&mut self, id: &str) {
        let _ = self.stops.release(id, true);
        if let Some(entry) = self.live.get_mut(id) {
            entry.mail.armed_service_turn = None;
            entry.mail.turn_seq = entry.mail.turn_seq.wrapping_add(1);
        }
    }
    pub fn new(owner: &str, limit: Limit) -> io::Result<Self> {
        let mut b = Self::base(owner, limit)?;
        if let Some(dir) = std::env::var_os("VIBE_AGENTS_STATE_DIR") {
            b.configure_work(Path::new(&dir), owner)?;
        }
        Ok(b)
    }
    fn base(owner: &str, limit: Limit) -> io::Result<Self> {
        if let Some(msg) = limit.configuration_warning() {
            eprintln!("{msg}");
        }
        let mut rpc = Dispatcher::default();
        rpc.runtime_id = nonce()?;
        rpc.source_id = Some("local".into());
        rpc.tokens
            .register(owner, Caller::Owner)
            .map_err(io::Error::other)?;
        methods::register(&mut rpc)?;
        stream::register(&mut rpc)?;
        let started = Instant::now();
        let epoch_ms = std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_millis() as u64;
        Ok(Self {
            service: None,
            started,
            epoch_ms,
            ticked: started,
            receipts: None,
            transfers: Default::default(),
            stops: Default::default(),
            structured_transport: None,
            consent: Default::default(),
            rpc,
            extensions: None,
            w5: None,
            work: None,
            identities: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            declined: false,
            skipped_while_paused: 0,
            awake: Default::default(),
            power: Self::power_preferences(&crate::catalog::settings::global()),
            finished: Default::default(),
            host: Daemon::configured(started, limit, crate::daemon::service::config()),
            live: BTreeMap::new(),
            sleeping: BTreeMap::new(),
            launch_session: spawn,
            stopping: false,
        })
    }
    pub fn reap(&mut self) {
        self.reap_with_tick(true);
    }
    fn reap_with_tick(&mut self, allow_tick: bool) {
        let tick = allow_tick && self.ticked.elapsed().as_secs() >= 1;
        if tick {
            self.ticked = Instant::now();
            self.host.sample(self.ticked, self.live.len() as u64);
        }
        self.drain_signals(tick);
        self.host.reap();
        if let Some(w) = &self.work {
            w.expire_waits();
        }
        let stops = &mut self.stops;
        self.live.retain(|id, item| {
            if self.host.session(id).is_some() {
                true
            } else {
                if let Some(w) = &self.work
                    && let Some(dispatch) = item.row["dispatch"].as_str()
                    && w.engine.reaped(dispatch, id, &item.token).is_err()
                {
                    return true;
                }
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
                self.identities.remove(id);
                self.snapshots.remove(id);
                let _ = stops.retire(id);
                item.mail.rescue(id, &mut self.transfers.pocket);
                self.rpc.tokens.revoke(&item.token);
                if let Some(w) = &mut self.work {
                    w.revoke(&item.token);
                }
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
            for (id, item) in &self.live {
                service.poll_bell(id, item.row["name"].as_str().unwrap_or("vibevm"));
            }
        }
        self.flush_service_deliveries();
        if allow_tick {
            self.update_power();
        }
    }
    #[cfg(all(test, unix))]
    fn working(&self) -> bool {
        self.service.as_ref().is_some_and(|s| {
            self.live
                .iter()
                .any(|(id, e)| e.row["kind"] == "agent" && s.working(id))
        })
    }
    fn update_power(&mut self) {
        let runs = self
            .live
            .iter()
            .filter(|(id, e)| {
                e.automated
                    || e.row["kind"] == "agent"
                        && self.service.as_ref().is_some_and(|s| s.working(id))
            })
            .map(|(id, _)| id.clone())
            .collect();
        let _ = self
            .awake
            .sync_runs(runs, &self.power, super::power::acquire);
    }
    pub fn dispatch(&mut self, r: Request) -> Value {
        let result = self.handle(&r);
        if r.method != "vibe.pty.bind" {
            self.update_power();
        }
        let mut response = reply(&r.id, &self.rpc.runtime_id, result, false);
        if r.method == "orch.send" && response["error"]["code"] == "dispatch_item_refused" {
            response["error"]["code"] = json!("invalid_argument");
            if let Some(message) = self
                .work
                .as_ref()
                .and_then(|w| w.guidance.lock().ok()?.take())
            {
                response["error"]["message"] = json!(message);
            }
        }
        if response["error"]["code"] == "sleeping" && r.params["en"] != true {
            response["error"]["message"] = json!("спит");
        }
        response
    }
    fn handle(&mut self, r: &Request) -> Result<Value, Code> {
        // Periodic disk sync can outlast the terminal's synchronized-frame hold.
        self.reap_with_tick(r.method != "vibe.pty.bind");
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
        if stream::METHODS.contains(&r.method.as_str()) {
            return self.stream_request(r);
        }
        if crate::state_api::w9_w10::METHODS.contains(&r.method.as_str()) {
            return self.extension_call(r, caller);
        }
        if crate::state_api::w5::METHODS.contains(&r.method.as_str()) {
            return self.w5_call(r);
        }
        if work::handles(&r.method) {
            return self.work_request(r, caller);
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
        let severed = matches!(r.method.as_str(), "service.health" | "service.shutdown")
            && self.live.keys().any(|id| self.host.session(id).is_none());
        let limit = self.host.admission.limit;
        match r.method.as_str() {
            "session.call" => self.session_request(p),
            "power.reconcile" => {
                self.power.mode = match p["mode"].as_u64() {
                    Some(1) => Mode::WhileWorking,
                    Some(2) => Mode::Always,
                    _ => Mode::Off,
                };
                self.power.team_block = p["team_block"] == true;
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
                json!({"running":true,"identity":worker_host::identity(),"severed":severed,"declined":self.declined,"pid":std::process::id(),"count":n,"ceiling":limit.count,"source":limit.source,"warning":limit.warning(n),"paused":self.host.admission.paused(),"pending":self.skipped_while_paused,"badge":self.awake.badge(p["en"]==true),"recovery":"healthy","windowTitle":self.service.as_ref().and_then(|s|s.window_title())}),
            ),
            "service.shutdown" => {
                if let Some(plan) = p.get("restart") {
                    if !severed
                        || plan["live_terminals"] != n
                        || worker_host::identity().is_none_or(|id| id != plan["identity"])
                    {
                        return Err("unverifiable");
                    }
                } else if n != 0 {
                    return Err("stop_live_sessions_first");
                }
                self.stopping = true;
                Ok(json!({"running":false}))
            }
            "service.handover" => {
                self.declined = true;
                Ok(json!({"accepted":false,"notice":DECLINED,"count":n}))
            }
            "automation.pause" => {
                self.host.pause(p["reason"].as_str().unwrap_or("manual"));
                Ok(
                    json!({"paused":self.host.admission.paused(),"pending":self.skipped_while_paused}),
                )
            }
            "automation.resume" => {
                let previous = self.host.admission.resume();
                self.skipped_while_paused = 0;
                Ok(json!({"previous":previous,"paused":false,"pending":self.skipped_while_paused}))
            }
            "pty.roster" => {
                let mut rows = vec![];
                for e in self.live.values_mut() {
                    let mut row = e.row.clone();
                    if row["kind"] == "agent"
                        && let Some(s) = &self.service
                        && let Some(id) = row["id"].as_str()
                        && let Ok(Some(state)) =
                            s.update(|engine, _| engine.get(&id.into()).map(|r| r.attention_state))
                    {
                        row["attention_state"] = json!(state);
                    }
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
            "pty.open" if p["automated"] == true && self.host.admission.paused().is_some() => {
                self.skipped_while_paused = self.skipped_while_paused.saturating_add(1);
                Ok(json!({"skipped":true,"queued":false,"pending":self.skipped_while_paused}))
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
pub mod proxy;
mod rpc_pty;
fn spawn(
    provider: &str,
    cwd: &Path,
    token: &str,
    args: Vec<String>,
    context: PaneContext,
) -> io::Result<Box<dyn Session>> {
    launch_planned_agent(
        provider,
        cwd,
        token,
        args,
        context,
        Default::default(),
        Default::default(),
    )
}
fn launch_planned_agent(
    provider: &str,
    cwd: &Path,
    token: &str,
    mut args: Vec<String>,
    context: PaneContext,
    mut env: BTreeMap<String, String>,
    exit: signals::Exit,
) -> io::Result<Box<dyn Session>> {
    use crate::{daemon::launch::TerminalExecutor, launch_seam::*};
    let name = if provider == "shell" {
        if cfg!(windows) { "cmd" } else { "sh" }
    } else {
        provider
    };
    let exe = rpc_pty::executable(name, cwd)?;
    if let Some(agent) = crate::Tier1Agent::from_app(provider)
        && agent.slug() == provider
    {
        use crate::catalog::settings;
        let prefs = settings::for_workspace(cwd);
        settings::update_policy(agent, &prefs, &exe, &mut args, &mut env);
    }
    if provider == "shell"
        || crate::Tier1Agent::from_app(provider).is_some_and(|agent| agent.slug() == provider)
    {
        proxy::apply(cwd, &mut env);
    }
    let keys = rpc_pty::launch_env::INHERITED;
    if crate::Tier1Agent::from_app(provider).is_some() || env.contains_key("VIBE_HOOK_PROVIDER") {
        env.insert("VIBE_PANE_KEY".into(), context.pane.into());
        env.insert("VIBE_LAUNCH_TOKEN".into(), token.into());
    }
    env.extend(context.environment());
    let mut spec = LaunchSpec {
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
    rpc_pty::plan_terminal(&mut spec)?;
    Ok(Box::new(signals::Tracked(
        TerminalExecutor { scrollback: 2000 }
            .open(spec)
            .map_err(io::Error::other)?,
        exit,
    )))
}
fn dimensions(p: &Value) -> Result<Size, Code> {
    let [w, h]: [u16; 2] =
        serde_json::from_value(json!([p["cols"], p["rows"]])).map_err(|_| "invalid_argument")?;
    if w == 0 || h == 0 || usize::from(w) * usize::from(h) > 250_000 {
        return Err("invalid_argument");
    }
    Ok(Size(w, h))
}

#[cfg(test)]
mod tests;
