#![deny(unsafe_code)]
use super::*;
use crate::{
    orchestration::{Actor, ApprovalStream, Engine, Error},
    teams::Team,
    trust::Profile,
};
use std::path::Path;
/// Bind token digests to verified terminal or chat identities at launch, never from params.
pub struct WorkApi {
    pub engine: Engine,
    pub teams: std::sync::Mutex<BTreeMap<String, Team>>,
    pub trust: Profile,
    sessions: BTreeMap<String, (String, bool)>,
    pub(crate) guidance: std::sync::Mutex<Option<String>>,
    subscriptions: ApprovalStream,
    waits: std::sync::Mutex<BTreeMap<(String, String), std::time::Instant>>,
}
impl WorkApi {
    pub fn new(engine: Engine, trust: Profile) -> Self {
        Self {
            engine,
            trust,
            teams: Default::default(),
            sessions: BTreeMap::new(),
            guidance: Default::default(),
            subscriptions: ApprovalStream::default(),
            waits: Default::default(),
        }
    }
    pub(crate) fn expire_waits(&self) {
        if let Ok(mut waits) = self.waits.lock() {
            waits.retain(|(session, id), until| {
                *until > std::time::Instant::now()
                    || self
                        .engine
                        .cancel_question(
                            Actor {
                                session,
                                person: false,
                            },
                            id,
                        )
                        .is_err_and(|e| !matches!(e, Error::Invalid("not_found")))
            });
        }
    }
    pub fn bind(&mut self, token: &str, session: &str, human_ui: bool) {
        self.sessions
            .insert(super::super::digest(token), (session.into(), human_ui));
    }
    pub fn revoke(&mut self, token: &str) {
        if let Some((session, _)) = self.sessions.remove(&super::super::digest(token)) {
            self.subscriptions.revoke(&session);
        }
    }
    pub fn register(&self, d: &mut Dispatcher) -> Result<(), String> {
        for name in "run_create run_use run_show run_list run_current handover reset request_show task_create task_update task_list gate_create gate_list gate_resolve send reply check inbox ask worker_start worker_stop worker_release worker_abandon worker_keep_open allow_auto_close worker_activity worker_list worker_read worker_show worker_ack dispatch_show tick coordinator_stop crew approvals approvals_subscribe approvals_snapshot approvals_unsubscribe prompt approve deny delegated handoff_end teams.provision teams.command teams.close trust.plan trust.apply trust.undo trust.entries".split_whitespace(){
 let method=if name.contains('.') {name.into()}else{format!("orch.{name}")};let scope=if name.starts_with("trust.")||matches!(name,"teams.close"|"teams.provision"){Scope::SettingsWrite}else{Scope::Workspace};d.register(&method,Method{scope,mobile:false,streaming:false,phases:vec![Phase::Orchestration]})?;
 }
        d.gates.open(Phase::Orchestration);
        Ok(())
    }
    pub fn dispatch(
        &self,
        d: &Dispatcher,
        r: &Request,
        cancel: &AtomicBool,
        audit: impl FnOnce(Caller, &str),
    ) -> Result<Value, Code> {
        let caller = d.admit(r, false, false, cancel, |_| false, audit)?;
        if !matches!(caller, Caller::Agent | Caller::Owner) {
            return Err("forbidden");
        }
        let (session, human) = self
            .sessions
            .get(&super::super::digest(&r.auth_token))
            .ok_or("unidentified")?;
        let a = Actor {
            session,
            person: *human && caller == Caller::Owner,
        };
        let p = &r.params;
        let text = |k: &str| {
            p[k].as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("invalid_argument")
        };
        let code = |e: Error| match e {
            Error::Invalid(s) => s,
            Error::DispatchGuidance(message) => {
                if let Ok(mut slot) = self.guidance.lock() {
                    *slot = Some(message);
                }
                "dispatch_item_refused"
            }
            _ => "storage_error",
        };
        if let Some(method) = r.method.strip_prefix("orch.") {
            if method.starts_with("approvals_") {
                let id = text("subscription")?;
                if method == "approvals_unsubscribe" {
                    return self.subscriptions.unsubscribe(session, id).map_err(code);
                }
                let scope = self.engine.call(a, "approval_scope", p).map_err(code)?;
                let run = scope.as_str().ok_or("bad_response")?;
                let entries = self
                    .engine
                    .call(a, "approvals", &json!({"run":run}))
                    .map_err(code)?;
                if method == "approvals_subscribe" {
                    self.subscriptions.open(session, id, run).map_err(code)?
                }
                return Ok(json!(
                    self.subscriptions
                        .snapshot(session, id, run, entries.as_array().ok_or("bad_response")?)
                        .map_err(code)?
                ));
            }
            if method == "ask" && p["poll"] == true {
                if p["timeout_ms"] != 0 {
                    return Err("invalid_argument");
                }
                let v = self.engine.call_until(a, method, p, cancel).map_err(code)?;
                let key = (
                    session.clone(),
                    v["id"].as_str().ok_or("bad_response")?.to_owned(),
                );
                let mut waits = self.waits.lock().map_err(|_| "offline")?;
                if v["timed_out"] == true && p["final_poll"] != true {
                    waits.insert(
                        key,
                        std::time::Instant::now() + std::time::Duration::from_secs(5),
                    );
                } else {
                    waits.remove(&key);
                }
                return Ok(v);
            }
            return match self.engine.call_until(a, method, p, cancel) {
                Err(_) if method == "crew" => Ok(
                    json!({"known":false,"message":"Connections are currently unknown","managed_by":[],"managing":[],"talking_with":[]}),
                ),
                Ok(v) if matches!(method, "prompt" | "approve" | "deny") => {
                    self.subscriptions.publish(&v).map_err(code)?;
                    Ok(v)
                }
                res => res.map_err(code),
            };
        }
        match r.method.as_str() {
            "teams.provision" => {
                let cwd = Path::new(text("cwd")?);
                use crate::teams::Mode;
                let mode = provision_mode(team_mode(cwd).as_deref()).ok_or("teams_disabled")?;
                let shim = if matches!(mode, Mode::InProcess) {
                    cwd
                } else {
                    Path::new(text("shim_dir")?)
                };
                if !cwd.is_absolute() || !cwd.is_dir() || !shim.is_dir() {
                    return Err("invalid_directory");
                }
                let mut base: BTreeMap<String, String> =
                    ["PATH", "HOME", "USERPROFILE", "SystemRoot", "SHELL"]
                        .into_iter()
                        .filter_map(|k| Some((k.to_owned(), std::env::var(k).ok()?)))
                        .collect();
                if p.get("shell").is_some() {
                    base.insert("SHELL".into(), text("shell")?.into());
                }
                let mut env = crate::teams::environment(
                    mode,
                    base,
                    shim,
                    p["binary"].as_str().map(Path::new),
                )
                .map_err(code)?;
                if !env.contains_key("VIBE_TEAM_ID") {
                    return Ok(json!({"env":env,"mode":"in-process"}));
                }
                env.entry("VIBE_TEAM_SHIM".to_owned())
                    .or_insert_with(|| "vibe".into());
                let id = env.get("VIBE_TEAM_ID").ok_or("unsupported_platform")?;
                let team = Team::new(
                    env.clone(),
                    cwd.into(),
                    Box::new(crate::launch_seam::LocalProcessExecutor),
                )
                .map_err(code)?;
                let mut teams = self.teams.lock().map_err(|_| "offline")?;
                if teams.len() >= 64 {
                    return Err("team_limit");
                }
                #[cfg(unix)]
                install_shim(shim)?;
                teams.insert(id.clone(), team);
                Ok(json!({"team":id,"env":env,"placement":{"quiet":true,"leader":"%1"}}))
            }
            "teams.command" => {
                let id = text("team")?;
                let teams = self.teams.lock().map_err(|_| "offline")?;
                let team = teams.get(id).ok_or("not_found")?;
                let args: Vec<String> =
                    serde_json::from_value(p["argv"].clone()).map_err(|_| "invalid_argument")?;
                Ok(team.command(id, text("token")?, text("pane")?, &args, cancel))
            }
            "teams.close" => {
                let id = text("team")?;
                let mut teams = self.teams.lock().map_err(|_| "offline")?;
                let closed = teams.get(id).ok_or("not_found")?.close();
                if closed {
                    teams.remove(id);
                }
                Ok(json!({"closed":closed}))
            }
            "trust.entries" => Ok(json!(self.trust.entries())),
            "trust.plan" | "trust.apply" | "trust.undo" => {
                if r.method != "trust.undo"
                    && !trust_allowed(&crate::catalog::settings::global()["workspace_trust"])
                {
                    return Err("workspace_untrusted");
                }
                if p.get("yes").is_some() {
                    return Err("invalid_argument");
                }
                let apply = if r.method == "trust.plan" {
                    None
                } else {
                    p["apply"].as_str()
                };
                let mut env: BTreeMap<String, String> = match p.get("env") {
                    Some(v) => serde_json::from_value(v.clone()).map_err(|_| "invalid_argument")?,
                    None => Default::default(),
                };
                if !env.contains_key("HOME") && !env.contains_key("USERPROFILE") {
                    // An explicit child map must not default its trust file to the daemon home.
                    if p.get("env").is_some() && !env.contains_key("CLAUDE_CONFIG_DIR") {
                        return Err("invalid_argument");
                    }
                    env.insert(
                        "HOME".into(),
                        self.trust.home.to_str().ok_or("invalid_directory")?.into(),
                    );
                }
                if p.get("env").is_none() && p.get("claude_config_dir").is_some() {
                    env.insert(
                        "CLAUDE_CONFIG_DIR".into(),
                        text("claude_config_dir")?.into(),
                    );
                }
                let child = Profile::from_child(&env, self.trust.ledger.clone()).map_err(code)?;
                child
                    .claude(
                        Path::new(text("workspace")?),
                        r.method == "trust.undo",
                        apply,
                    )
                    .map_err(code)
            }
            _ => Err("method_not_found"),
        }
    }
}

#[test]
fn abandoned_poll_expires_but_completed_timeout_is_resumable() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::memory().unwrap();
    let a = Actor {
        session: "owner",
        person: true,
    };
    engine
        .call(
            a,
            "run_create",
            &json!({"request":"run","objective":"test"}),
        )
        .unwrap();
    let profile = Profile {
        home: dir.path().into(),
        claude_dir: None,
        ledger: dir.path().join("ledger"),
    };
    let work = WorkApi::new(engine, profile);
    let q = work
        .engine
        .call(
            a,
            "ask",
            &json!({"request":"question","question":"continue?","wait":true,"timeout_ms":0}),
        )
        .unwrap();
    let resume = json!({"resume":q["id"],"timeout_ms":0});
    work.expire_waits();
    assert_eq!(
        work.engine.call(a, "ask", &resume).unwrap()["timed_out"],
        true
    );
    work.waits.lock().unwrap().insert(
        (a.session.into(), q["id"].as_str().unwrap().into()),
        std::time::Instant::now(),
    );
    work.expire_waits();
    assert!(work.waits.lock().unwrap().is_empty());
    assert_eq!(
        work.engine.call(a, "ask", &resume).unwrap()["status"],
        "cancelled"
    );
}

// Only the personal local project layer may override global launch settings.
fn team_mode(cwd: &Path) -> Option<String> {
    let mode = |agents: &toml::Table| agents.get("agent_teams_mode")?.as_str().map(String::from);
    for root in cwd.ancestors() {
        let local = root.join(".vibe/settings.local.toml");
        if let Ok(raw) = std::fs::read_to_string(local) {
            let table = raw.parse::<toml::Table>().ok()?;
            if let Some(value) = table
                .get("agents")
                .and_then(|a| a.as_table())
                .and_then(mode)
            {
                return Some(value);
            }
            break;
        }
        if root.join(".git").exists() {
            break;
        }
    }
    crate::sessions::history::global_agents()
        .as_ref()
        .and_then(mode)
}

#[cfg(unix)]
fn install_shim(dir: &Path) -> Result<(), Code> {
    use std::{
        fs,
        io::Write,
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
    };
    const SCRIPT: &[u8] =
        b"#!/bin/sh\nexec \"${VIBE_TEAM_SHIM:?}\" agents teams command -- \"$@\"\n";
    let path = dir.join("tmux");
    match fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(mut file) => file
            .write_all(SCRIPT)
            .and_then(|()| file.set_permissions(fs::Permissions::from_mode(0o755)))
            .map_err(|_| "shim_install_failed"),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(&path).map_err(|_| "shim_conflict")?;
            if meta.is_file()
                && meta.len() == SCRIPT.len() as u64
                && meta.permissions().mode() & 0o7777 == 0o755
                && fs::read(&path).is_ok_and(|v| v == SCRIPT)
            {
                Ok(())
            } else {
                Err("shim_conflict")
            }
        }
        Err(_) => Err("shim_install_failed"),
    }
}

fn trust_allowed(value: &Value) -> bool {
    value
        .as_bool()
        .unwrap_or(matches!(value.as_str(), Some("ask" | "trusted")))
}
#[test]
fn workspace_trust_modes() {
    for (v, on) in [
        (json!(false), false),
        (json!(true), true),
        (json!("ask"), true),
        (json!("do-not-touch"), false),
        (json!("untrusted"), false),
    ] {
        assert_eq!(trust_allowed(&v), on);
    }
}

fn provision_mode(setting: Option<&str>) -> Option<crate::teams::Mode> {
    use crate::teams::Mode;
    match setting {
        Some("native-panes-shim" | "native-panes") if !cfg!(windows) => Some(Mode::NativePanes),
        Some("in-process" | "native-panes-shim" | "native-panes") => Some(Mode::InProcess),
        _ => None,
    }
}
#[test]
fn registered_team_mode_provisions() {
    use crate::teams::Mode;
    for value in ["native-panes-shim", "native-panes"] {
        let mode = provision_mode(Some(value)).unwrap();
        assert_eq!(matches!(mode, Mode::InProcess), cfg!(windows));
        assert_eq!(matches!(mode, Mode::NativePanes), !cfg!(windows));
    }
    assert!(provision_mode(Some("off")).is_none());
}
