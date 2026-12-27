#![deny(unsafe_code)]
use super::*;
#[path = "remote_plans.rs"]
mod plans;
use crate::{
    automations::{self as auto, Checked, Rule, Wait},
    bots::{Bot, Home, Memory, preferences::Bots},
    remote::{
        Caller::Person,
        pairing::{Capability, Devices},
        relay, wsl_vm,
    },
    state_api::{
        w5::text,
        w9_w10::{Hosts, private},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default, Serialize, Deserialize)]
struct Index {
    rules: BTreeMap<String, (String, bool)>,
    bots: BTreeMap<String, (String, Home)>,
    waits: Vec<Wait>,
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn read(dir: &Path, kind: &str, name: &str, receipt: &str) -> Checked<String> {
    if !auto::safe_name(name) {
        return Err("invalid_name");
    }
    let path = dir.join(kind).join(format!("{name}.md"));
    if path.is_symlink() {
        return Err("storage");
    }
    let data = fs::read_to_string(path).map_err(|_| "storage")?;
    if auto::digest(&data) != receipt {
        return Err("Trust this text");
    }
    Ok(data)
}
pub(super) struct State {
    dir: PathBuf,
    hosts: Hosts,
    index: Index,
    bindings: BTreeMap<String, (String, String)>,
    scheduler: auto::Host,
    devices: Option<Devices>,
    vm: wsl_vm::Vm,
    relay: Option<relay::Splice>,
    webhook: auto::Webhook,
}
impl State {
    pub(super) fn open(root: &Path) -> io::Result<Self> {
        let dir = root.canonicalize()?;
        for sub in ["automations", "bots", "workflows"] {
            private(&dir.join(sub))?;
        }
        let file = dir.join("workflows/index.json");
        if file.is_symlink() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let index: Index = match fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Index::default(),
            Err(e) => return Err(e),
        };
        let mut scheduler = auto::Host::default();
        for (name, (receipt, enabled)) in &index.rules {
            if let Ok(data) = read(&dir, "automations", name, receipt) {
                scheduler
                    .install(Caller::Owner, &data, receipt, now())
                    .map_err(io::Error::other)?;
                scheduler
                    .pause(Caller::Owner, Some(name), !*enabled)
                    .map_err(io::Error::other)?;
            }
        }
        Ok(Self {
            hosts: Hosts::open(&dir)?,
            dir,
            index,
            bindings: Default::default(),
            scheduler,
            devices: None,
            vm: Default::default(),
            relay: None,
            webhook: Default::default(),
        })
    }
    fn save(&self) -> Checked<()> {
        auto::atomic(
            &self.dir.join("workflows/index.json"),
            &serde_json::to_string(&self.index).map_err(|_| "storage")?,
            false,
        )
        .map_err(|_| "storage")
    }
    fn remote(&mut self, m: &str, p: &Value) -> Checked<Value> {
        match m {
            "remote.pair.create" => {
                if p["tty"] != true {
                    return Err("console_required");
                }
                let mut d = Devices::local(&self.dir).map_err(|_| "storage")?;
                let code = d
                    .issue(
                        Person,
                        true,
                        crate::remote::Caller::Mobile,
                        [Capability::View].into(),
                        now() as u64,
                    )
                    .map_err(|_| "pair_denied")?;
                let reach = d.pending_reach().ok_or("pair_denied")?;
                self.devices = Some(d);
                Ok(json!({"code":code.qr_payload(),"expires_in":600,"reach":reach}))
            }
            "remote.pair.verify" => {
                let device =
                    serde_json::from_value(p["device"].clone()).map_err(|_| "invalid_device")?;
                self.devices
                    .as_mut()
                    .ok_or("pair_denied")?
                    .exchange(text(p, "code")?, device, now() as u64)
                    .map_err(|_| "pair_denied")?;
                Ok(json!({"verified":true}))
            }
            "remote.pair.revoke" => {
                let device =
                    serde_json::from_value(p["device"].clone()).map_err(|_| "invalid_device")?;
                self.devices.as_mut().ok_or("pair_denied")?.request_revoke(
                    Person,
                    device,
                    p["confirmed"] == true,
                )?;
                Ok(json!({"revoked":true}))
            }
            "remote.vm.status" => {
                Ok(json!({"state":format!("{:?}",self.vm.state()).to_lowercase()}))
            }
            "remote.relay.status" => Ok(json!({"connected":self.relay.is_some()})),
            "remote.wsl.list" => Ok(json!({"distributions":distributions()?})),
            "remote.wsl.startup" => plans::wsl(p["workspace"].as_str()),
            "remote.emulator.plan" => plans::emulator(p),
            "remote.ssh.startup" => {
                self.hosts.reload()?;
                let prefs = crate::catalog::settings::global();
                let delay = crate::remote::ssh::Reconnect::default().startup(&prefs);
                let hosts: Vec<_> = self.hosts.names().filter(|_| delay.is_some()).collect();
                Ok(json!({"delay_secs":delay,"hosts":hosts}))
            }
            _ => self.hosts.call(m, p),
        }
    }
    fn automations(&mut self, m: &str, p: &Value, c: Caller, paused: bool) -> Checked<Value> {
        let t = now();
        match m {
            "automations.list" => {
                let rules:Vec<_>=self.index.rules.iter().map(|(name,(hash,enabled))|json!({"name":name,"enabled":enabled,"trusted":read(&self.dir,"automations",name,hash).is_ok()})).collect();
                Ok(json!({"rules":rules}))
            }
            "automations.toggle" => {
                let name = text(p, "name")?;
                let old = self.index.rules.get(name).cloned();
                let enabled = p["enabled"]
                    .as_bool()
                    .unwrap_or_else(|| !old.as_ref().is_some_and(|v| v.1));
                let (data, receipt) = if let Some(data) = p["text"].as_str() {
                    let rule = Rule::parse(data)?;
                    if rule.meta().name != name || p["trust"] != true {
                        return Err("Trust this text");
                    }
                    let receipt =
                        Rule::save(&self.dir.join("automations"), c, data, old.is_none())?;
                    (data.into(), receipt)
                } else {
                    let (receipt, _) = old.ok_or("unknown rule")?;
                    (read(&self.dir, "automations", name, &receipt)?, receipt)
                };
                self.scheduler.install(c, &data, &receipt, t)?;
                self.scheduler.pause(c, Some(name), !enabled)?;
                self.index.rules.insert(name.into(), (receipt, enabled));
                self.save()?;
                Ok(json!({"enabled":enabled}))
            }
            "automations.run_now" => {
                let name = text(p, "name")?;
                let (receipt, enabled) = self.index.rules.get(name).ok_or("unknown rule")?;
                if paused || !*enabled {
                    return Err("paused");
                }
                read(&self.dir, "automations", name, receipt)?;
                let (run, _) = self.scheduler.manual(c, name)?;
                Ok(json!({"queued":true,"run":run}))
            }
            "automations.waits.list" => Ok(json!({"waits":self.index.waits})),
            "automations.waits.add" => {
                let target = text(p, "target")?;
                let by = serde_json::from_value(p["by"].clone()).map_err(|_| "invalid_time")?;
                let wait = Wait::create(
                    c,
                    target,
                    "",
                    target,
                    text(p, "pr")?,
                    t,
                    p["once"] == true,
                    by,
                )?;
                self.index.waits.push(wait);
                self.save()?;
                Ok(json!({"added":true}))
            }
            "automations.tick" => {
                self.scheduler.pause(c, None, paused)?;
                for (name, (receipt, enabled)) in &self.index.rules {
                    let trusted = read(&self.dir, "automations", name, receipt).is_ok();
                    if trusted {
                        self.scheduler.pause(c, Some(name), !*enabled)?;
                    } else {
                        let _ = self.scheduler.pause(c, Some(name), true);
                    }
                }
                self.scheduler.tick(t, true);
                Ok(json!({"missed":self.scheduler.inbox().len(),"paused":paused}))
            }
            "automations.webhook.verify" => {
                let key = self.dir.join("workflows/webhook.key");
                if key.is_symlink() {
                    return Err("webhook refused");
                }
                let secret = fs::read(key).map_err(|_| "webhook refused")?;
                let headers: Vec<(String, String)> =
                    serde_json::from_value(p["headers"].clone()).map_err(|_| "webhook refused")?;
                let headers: Vec<_> = headers
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                self.webhook.verify(
                    &secret,
                    &headers,
                    p["body"].as_str().ok_or("webhook refused")?.as_bytes(),
                    t,
                    60,
                )?;
                Ok(json!({"verified":true}))
            }
            _ => Err("unknown_method"),
        }
    }
    fn bots(&mut self, m: &str, p: &Value, c: Caller) -> Checked<Value> {
        let dir = self.dir.join("bots");
        let workspace = match p.get("workspace") {
            Some(path) => PathBuf::from(path.as_str().ok_or("invalid_argument")?),
            None => std::env::current_dir().map_err(|_| "workspace_unavailable")?,
        };
        let prefs = Bots::for_workspace(&workspace);
        if m == "bots.list" && p["operation"] != "policy" {
            let bots:Vec<_>=self.index.bots.iter().map(|(name,(receipt,home))|json!({"name":name,"sleeping":home.sleeping,"mail":home.mail.len(),"trusted":read(&self.dir,"bots",name,receipt).is_ok()})).collect();
            return Ok(json!({"bots":bots}));
        }
        if m == "bots.create" && p["operation"] == "from_preferences" {
            prefs.enabled()?;
            let name = prefs.creation_name()?;
            if self.index.bots.contains_key(name) {
                return Err("duplicate_bot");
            }
            let receipt = prefs.create(
                c,
                &dir,
                text(p, "seed")?,
                None,
                |_, _| false,
                |def| {
                    let Some(agent) = crate::Tier1Agent::from_app(&def.agent) else {
                        return false;
                    };
                    let catalog = crate::catalog::preflight::Search::local();
                    def.profile.is_none()
                        && !catalog.disabled.contains(&agent)
                        && catalog
                            .check(&crate::launch_seam::LocalProcessExecutor, &workspace, agent)
                            .launchable()
                },
            )?;
            self.index
                .bots
                .insert(name.into(), (receipt, Home::default()));
            self.save()?;
            return Ok(json!({"name":name}));
        }
        if m == "bots.create" {
            let data = p["text"].as_str().ok_or("invalid_argument")?;
            let bot = Bot::parse(data, true)?;
            let name = &bot.definition().name;
            if self.index.bots.contains_key(name) {
                return Err("duplicate_bot");
            }
            let receipt = Bot::save(&dir, c, data, true, true, |_| true)?;
            self.index
                .bots
                .insert(name.clone(), (receipt, Home::default()));
            self.save()?;
            return Ok(json!({"name":name}));
        }
        let name = text(p, "name")?;
        let (receipt, home) = self.index.bots.get_mut(name).ok_or("unknown_bot")?;
        let data = read(&self.dir, "bots", name, receipt)?;
        let memory = || Memory::open(&self.dir, name);
        match m {
            // Owner-only policy preview: candidate IDs are filtered, never used
            // to open projects, start servers or issue launch grants.
            "bots.list" => {
                let bot = Bot::parse(&data, true)?;
                let candidates = |key: &str| -> Checked<Vec<String>> {
                    if p[key].is_null() {
                        return Ok(Vec::new());
                    }
                    serde_json::from_value(p[key].clone()).map_err(|_| "invalid_argument")
                };
                let mut projects = Vec::new();
                prefs.import_skills(&candidates("projects")?, |id| projects.push(id.to_owned()))?;
                let mut servers = Vec::new();
                prefs.attach_servers(&bot, &candidates("servers")?, |id| {
                    servers.push(id.to_owned())
                })?;
                let action = text(p, "action")?;
                let allowed = prefs
                    .admit(&bot, p["profile_allows"] == true, action)
                    .is_ok();
                return Ok(
                    json!({"projects":projects,"servers":servers,"mode":prefs.permission_mode()?,"would_allow":allowed,"templates":prefs.templates(c,&bot)?,"agent":bot.definition().agent}),
                );
            }
            "bots.send_mail" if p["operation"] == "submit" => {
                prefs.enabled()?;
                if home.sleeping {
                    return Err("bot sleeping");
                }
                let mut next = home.clone();
                next.thread.draft = text(p, "message")?.into();
                prefs.submit(
                    &mut next,
                    &now().to_string(),
                    false,
                    false,
                    &mut Default::default(),
                )?;
                *home = next;
                let count = home.thread.messages.len();
                self.save()?;
                return Ok(json!({"messages":count}));
            }
            "bots.send_mail" if p["operation"] == "reply" => {
                prefs.enabled()?;
                home.reply(&now().to_string(), text(p, "message")?.into());
                let mut notify = false;
                prefs.notify(name, "review", || notify = true);
                self.save()?;
                return Ok(json!({"notify":notify}));
            }
            "bots.sleep" => home.sleep(c)?,
            "bots.wake" => home.sleeping = false,
            "bots.send_mail" => home.receive(text(p, "message")?.into()),
            "bots.memory.list" => {
                let mem = memory()?;
                let mut out = json!({"text":mem.load(c,name,None)?});
                if c == Caller::Owner {
                    out["history"] = json!(mem.history(c, now())?);
                }
                return Ok(out);
            }
            "bots.memory.forget" => memory()?.forget(c, name, now(), text(p, "line")?)?,
            "bots.memory.undo" => {
                memory()?.undo(c, now(), p["id"].as_u64().ok_or("missing_id")?)?
            }
            "bots.delete" => {
                let bot = p["delete_bot"] == true;
                let notes = p["delete_memory"] == true;
                if !bot && !notes {
                    return Err("confirmation_required");
                }
                if bot {
                    Bot::parse(&data, true)?.delete(
                        &dir,
                        c,
                        true,
                        !home.thread.draft.is_empty(),
                    )?;
                    self.index.bots.remove(name);
                    self.bindings.retain(|_, (_, bot)| bot != name);
                    self.save()?;
                }
                if notes {
                    memory()?.delete_memory(c, true)?;
                }
                return Ok(json!({"bot_deleted":bot,"memory_deleted":notes}));
            }
            _ => return Err("unknown_method"),
        }
        self.save()?;
        Ok(json!({"ok":true}))
    }
}
impl Bridge {
    pub(super) fn extension_call(&mut self, r: &Request, c: Caller) -> Checked<Value> {
        let m = r.method.as_str();
        let p = &r.params;
        if m.starts_with("automations.") {
            auto::person(c)?;
        }
        if m == "bots.memory.undo" {
            crate::bots::memory_person(c, p["en"] == false)?;
        }
        if c != Caller::Owner {
            if c != Caller::Agent || !matches!(m, "bots.memory.list" | "bots.memory.forget") {
                return Err("forbidden");
            }
            let state = self.extensions.as_ref().ok_or("forbidden")?;
            if !state.bindings.iter().any(|(id, (incarnation, bot))| {
                p["name"].as_str() == Some(bot.as_str())
                    && self.live.get(id).is_some_and(|entry| {
                        r.matches_launch(&entry.token) && auto::digest(&entry.token) == *incarnation
                    })
            }) {
                return Err("forbidden");
            }
        }
        let paused = self.host.admission.paused();
        if m == "automations.pause_status" {
            return Ok(
                json!({"paused":paused.is_some(),"reason":paused,"pending":self.skipped_while_paused}),
            );
        }
        let state = self.extensions.as_mut().ok_or("state_unavailable")?;
        if m == "bots.bind_session" {
            let id = text(p, "session")?;
            let name = text(p, "name")?;
            let entry = self.live.get(id).ok_or("unknown_session")?;
            let (receipt, _) = state.index.bots.get(name).ok_or("unknown_bot")?;
            let bot = Bot::parse(&read(&state.dir, "bots", name, receipt)?, true)?;
            if entry.row["kind"] != "agent" || entry.row["provider"] != bot.definition().agent {
                return Err("forbidden");
            }
            state.bindings.retain(|id, _| self.live.contains_key(id));
            state
                .bindings
                .insert(id.into(), (auto::digest(&entry.token), name.into()));
            return Ok(json!({"ok":true}));
        }
        if m.starts_with("remote.") {
            state.remote(m, p)
        } else if m.starts_with("bots.") {
            state.bots(m, p, c)
        } else {
            state.automations(m, p, c, paused.is_some())
        }
    }
}
use crate::accounts::placement::distributions;

#[test]
fn memory_requires_owner_bound_live_launch() {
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

    b.extensions = Some(State::open(dir.path()).unwrap());
    let req = |token: &str, method: &str, params: Value| {
        serde_json::from_value(json!({"id":"a","method":method,"authToken":token,"params":params}))
            .unwrap()
    };
    let row = b
        .launch(&json!({"provider":"codex","cwd":dir.path()}))
        .unwrap();
    let id = row["id"].as_str().unwrap();
    let token = b.live[id].token.clone();
    assert_eq!(
        b.handle(&req(&token, "automations.list", json!({}))),
        Err("Person only: automations")
    );
    b.handle(&req(
        "owner",
        "bots.create",
        json!({"text":"+++\nname=\"oak\"\nagent=\"codex\"\nskills=[]\n+++\nReview"}),
    ))
    .unwrap();
    let params = json!({"session":id,"name":"oak"});
    let list = req(&token, "bots.memory.list", params.clone());
    assert_eq!(b.handle(&list), Err("forbidden"));
    assert_eq!(
        b.handle(&req(&token, "bots.bind_session", params.clone())),
        Err("forbidden")
    );
    b.handle(&req("owner", "bots.bind_session", params))
        .unwrap();
    let mem = Memory::open(dir.path(), "oak").unwrap();
    mem.remember(Caller::Owner, "oak", now(), "hello").unwrap();
    let result = b.handle(&list).unwrap();
    assert!(result["text"].as_str().unwrap().contains("hello"));
    assert!(result.get("history").is_none());
    assert_eq!(
        b.handle(&req(&token, "bots.memory.list", json!({"name":"other"}))),
        Err("forbidden")
    );
    b.handle(&req(
        &token,
        "bots.memory.forget",
        json!({"name":"oak","line":result["text"].as_str().unwrap().trim()}),
    ))
    .unwrap();
    assert!(
        !b.handle(&list).unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("hello")
    );
    let change = mem
        .history(Caller::Owner, now())
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .max()
        .unwrap();
    let undo = json!({"name":"oak","id":change});
    assert_eq!(
        b.dispatch(req(&token, "bots.memory.undo", undo.clone()))["error"]["message"],
        "Person only: bot memory"
    );
    assert_eq!(
        b.handle(&req(&token, "bots.memory.undo", json!({"en":false}))),
        Err("Только для человека: память бота")
    );
    assert!(
        !b.handle(&list).unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("hello")
    );
    b.handle(&req("owner", "bots.memory.undo", undo)).unwrap();
    assert!(
        b.handle(&list).unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("hello")
    );
}

#[test]
fn pairing_reuses_installation() {
    let dir = tempfile::tempdir().unwrap();
    let issue = || {
        State::open(dir.path())
            .unwrap()
            .remote("remote.pair.create", &json!({"tty":true}))
            .unwrap()["code"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let a = issue();
    let b = issue();
    assert_ne!(a, b);
    assert_eq!(&a[..42], &b[..42]);
}
