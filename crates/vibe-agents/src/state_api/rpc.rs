#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
pub type Code = &'static str;
#[path = "work.rs"]
mod work;
pub use work::WorkApi;
#[derive(Copy, Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Caller {
    Owner,
    Agent,
    Mobile,
    MobileDelegated,
    RuntimePaired,
    BotShare,
}
#[derive(Copy, Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    Workspace,
    DesktopControl,
    AccountsAdmin,
    SettingsWrite,
    SkillsAdmin,
    PairingAdmin,
    HostAdmin,
    DeviceSelf,
}
impl Caller {
    pub fn allows(self, scope: Scope, mobile_allowed: bool, desktop_grant: bool) -> bool {
        match self {
            Self::Owner => true,
            Self::BotShare => false,
            _ if scope == Scope::PairingAdmin => false,
            Self::Agent => scope == Scope::Workspace,
            Self::Mobile | Self::MobileDelegated => mobile_allowed,
            Self::RuntimePaired => scope != Scope::DesktopControl || desktop_grant,
        }
    }
}
/// Populated only by trusted launch/transport code. Neither caller nor grants are request fields.
#[derive(Default)]
pub struct Tokens(BTreeMap<String, Caller>);
impl Tokens {
    pub fn register(&mut self, token: &str, caller: Caller) -> Result<(), Code> {
        if token.is_empty() {
            return Err("unauthorized");
        }
        let hash = super::digest(token);
        if self.0.contains_key(&hash) {
            return Err("duplicate_token");
        }
        self.0.insert(hash, caller);
        Ok(())
    }
    pub fn launched(&mut self, launch_token: &str) -> Result<(), Code> {
        self.register(launch_token, Caller::Agent)
    }
    pub fn revoke(&mut self, token: &str) {
        self.0.remove(&super::digest(token));
    }
    pub fn authenticate(&self, token: &str) -> Result<Caller, Code> {
        let hash = super::digest(token);
        self.0
            .iter()
            .find(|(k, _)| bool::from(k.as_bytes().ct_eq(hash.as_bytes())))
            .map(|(_, v)| *v)
            .ok_or("unauthorized")
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Accounts,
    SessionSearch,
    Orchestration,
    UnshownPlacement,
}
#[derive(Default)]
pub struct Gates(Mutex<BTreeSet<Phase>>, Condvar);
impl Gates {
    pub fn open(&self, p: Phase) {
        self.0.lock().unwrap().insert(p);
        self.1.notify_all()
    }
    pub fn wait(&self, required: &[Phase], cancel: &AtomicBool) -> Result<(), Code> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut ready = self.0.lock().unwrap();
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("vibe_daemon_offline");
            }
            if required.iter().all(|p| ready.contains(p)) {
                return Ok(());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("vibe_daemon_offline");
            }
            ready = self
                .1
                .wait_timeout(ready, left.min(Duration::from_millis(10)))
                .unwrap()
                .0;
        }
    }
}
#[derive(Clone)]
pub struct Method {
    pub scope: Scope,
    pub mobile: bool,
    pub streaming: bool,
    pub phases: Vec<Phase>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    pub method: String,
    #[serde(default)]
    auth_token: String,
    #[serde(default = "empty")]
    pub params: Value,
    pub expected_runtime_source: Option<Value>,
    pub binary_channel: Option<Value>,
}
impl Request {
    pub(crate) fn matches_launch(&self, token: &str) -> bool {
        self.auth_token == token
    }
}
fn empty() -> Value {
    json!({})
}
#[derive(Default)]
pub struct Dispatcher {
    pub tokens: Tokens,
    pub runtime_id: String,
    pub source_id: Option<String>,
    pub gates: Gates,
    methods: BTreeMap<String, Method>,
}
impl Dispatcher {
    pub(crate) fn register_host_services(&mut self) -> Result<(), String> {
        for &name in super::w9_w10::METHODS {
            let scope = if name.starts_with("automations.")
                || matches!(
                    name,
                    "bots.memory.list" | "bots.memory.forget" | "bots.memory.undo"
                ) {
                // The bridge enforces person-only automation and launch-bound memory.
                Scope::Workspace
            } else if name.starts_with("remote.pair.") {
                Scope::PairingAdmin
            } else {
                Scope::HostAdmin
            };
            self.register(
                name,
                Method {
                    scope,
                    mobile: false,
                    streaming: false,
                    phases: vec![Phase::UnshownPlacement],
                },
            )?;
        }
        Ok(())
    }
    pub(crate) fn scope(&self, method: &str) -> Option<Scope> {
        self.methods.get(method).map(|m| m.scope)
    }
    pub fn register(&mut self, name: &str, m: Method) -> Result<(), String> {
        if self.methods.contains_key(name) {
            return Err(format!("duplicate_rpc_method:{name}"));
        }
        self.methods.insert(name.into(), m);
        Ok(())
    }
    pub fn admit(
        &self,
        request: &Request,
        streaming: bool,
        desktop_grant: bool,
        cancel: &AtomicBool,
        recognizes: impl Fn(&str) -> bool,
        audit: impl FnOnce(Caller, &str),
    ) -> Result<Caller, Code> {
        let r = request;
        if r.id.is_empty() || r.method.is_empty() {
            return Err("bad_request");
        }
        let caller = self.tokens.authenticate(&r.auth_token)?;
        audit(caller, &r.method);
        if caller == Caller::BotShare {
            return Err("forbidden");
        }
        let m = self.methods.get(&r.method).ok_or("method_not_found")?;
        if !caller.allows(m.scope, m.mobile, desktop_grant) {
            return Err("forbidden");
        }
        if let Some(source) = &r.expected_runtime_source {
            let field = |k: &str| {
                source[k]
                    .as_str()
                    .filter(|s| (1..=4096).contains(&s.chars().count()))
                    .ok_or("bad_request")
            };
            let (src, rt) = (field("sourceId")?, field("runtimeId")?);
            if src != self.source_id.as_deref().ok_or("host_origin_unverified")?
                || rt != self.runtime_id
            {
                return Err("host_origin_mismatch");
            }
        }
        if m.streaming && !streaming {
            return Err("method_not_supported");
        }
        let mut phases = m.phases.clone();
        let p = &r.params;
        if r.method.starts_with("orchestration.") {
            phases.push(Phase::Orchestration)
        }
        if match r.method.as_str() {
            "agents.spawn" => p["reuse_pty"] != true,
            "managed_session.ensure" => p["kind"] == "explicit",
            "pty.open" => {
                [
                    "agent",
                    "agentId",
                    "launch",
                    "resume",
                    "fork",
                    "launch_member",
                    "resumeSessionId",
                    "forkSessionId",
                ]
                .iter()
                .any(|k| !p[*k].is_null())
                    || p["command"].as_str().is_some_and(recognizes)
            }
            _ => false,
        } {
            phases.push(Phase::Accounts)
        }
        self.gates.wait(&phases, cancel)?;
        Ok(caller)
    }
}
#[derive(Default, Deserialize, Serialize, Clone, Copy)]
pub struct Version {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub minimum: u32,
}
impl Version {
    pub fn negotiate(self, server: Self) -> Result<(), Code> {
        if self.version < server.minimum {
            Err("client-version-low")
        } else if server.version < self.minimum {
            Err("server-version-low")
        } else {
            Ok(())
        }
    }
}
pub fn capabilities(v: &Value) -> Result<BTreeSet<String>, Code> {
    v.as_array()
        .filter(|a| a.len() <= 256)
        .ok_or("invalid_argument")?
        .iter()
        .map(|x| {
            x.as_str()
                .filter(|s| (1..=128).contains(&s.chars().count()))
                .map(str::to_owned)
                .ok_or("invalid_argument")
        })
        .collect()
}
pub fn reply(id: &str, runtime: &str, result: Result<Value, Code>, stream: bool) -> Value {
    let mut frame = json!({"id":id,"ok":result.is_ok(),"_meta":{"runtimeId":runtime}});
    match result {
        Ok(v) => {
            frame["result"] = v;
            if stream {
                frame["streaming"] = true.into();
            }
        }
        Err(code) => {
            frame["error"] = json!({"code":code,"message":code,"retryable":matches!(code,"host_overloaded"|"vibe_daemon_offline"|"write_denied")});
        }
    }
    frame
}
pub fn response(frame: &Value, id: &str, runtime: &str) -> Result<Option<Value>, Code> {
    if frame["_keepalive"] == true {
        return Ok(None);
    }
    if frame["id"] != id {
        return Err("malformed_host_reply");
    }
    if frame["_meta"]["runtimeId"]
        .as_str()
        .is_some_and(|s| s != runtime)
    {
        return Err("vibe_daemon_offline");
    }
    match frame["ok"].as_bool() {
        Some(true) if frame["_meta"]["runtimeId"] == runtime && frame.get("result").is_some() => {
            Ok(Some(reply(
                id,
                runtime,
                Ok(frame["result"].clone()),
                frame["streaming"] == true,
            )))
        }
        Some(false) if frame["error"]["code"].is_string() => {
            let e = &frame["error"];
            Ok(Some(
                json!({"id":id,"ok":false,"_meta":{"runtimeId":runtime},"error":{"code":e["code"],"message":e["message"],"data":e["data"]}}),
            ))
        }
        _ => Err("malformed_host_reply"),
    }
}
#[test]
fn scope_matrix() {
    use Caller::*;
    use Scope::*;
    for (caller, allowed) in [
        (Owner, "11111111"),
        (Agent, "10000000"),
        (Mobile, "11111011"),
        (MobileDelegated, "11111011"),
        (RuntimePaired, "10111011"),
        (BotShare, "00000000"),
    ] {
        for (i, s) in [
            Workspace,
            DesktopControl,
            AccountsAdmin,
            SettingsWrite,
            SkillsAdmin,
            PairingAdmin,
            HostAdmin,
            DeviceSelf,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(caller.allows(s, true, false), allowed.as_bytes()[i] == b'1');
            if matches!(caller, Mobile | MobileDelegated) {
                assert!(!caller.allows(s, false, true))
            }
            if s == PairingAdmin {
                assert_eq!(caller.allows(s, true, true), caller == Owner)
            }
        }
    }
    assert!(RuntimePaired.allows(DesktopControl, false, true));
}
#[test]
fn audited_token() {
    let mut d = Dispatcher::default();
    d.tokens.launched("test").unwrap();
    d.register(
        "pair",
        Method {
            scope: Scope::PairingAdmin,
            mobile: true,
            streaming: false,
            phases: vec![],
        },
    )
    .unwrap();
    let r = serde_json::from_value(
        json!({"id":"a","method":"pair","authToken":"test","caller":"owner"}),
    )
    .unwrap();
    assert_eq!(
        d.admit(
            &r,
            false,
            true,
            &AtomicBool::new(false),
            |_| false,
            |c, _| assert_eq!(c, Caller::Agent)
        ),
        Err("forbidden")
    )
}
