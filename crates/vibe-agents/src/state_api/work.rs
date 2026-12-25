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
    pub teams: BTreeMap<String, Team>,
    pub trust: Profile,
    sessions: BTreeMap<String, (String, bool)>,
    subscriptions: ApprovalStream,
}
impl WorkApi {
    pub fn new(engine: Engine, trust: Profile) -> Self {
        Self {
            engine,
            trust,
            teams: BTreeMap::new(),
            sessions: BTreeMap::new(),
            subscriptions: ApprovalStream::default(),
        }
    }
    pub fn bind(&mut self, token: &str, session: &str, human_ui: bool) {
        self.sessions
            .insert(super::super::digest(token), (session.into(), human_ui));
    }
    pub fn revoke(&mut self, token: &str) {
        self.sessions.remove(&super::super::digest(token));
    }
    pub fn register(&self, d: &mut Dispatcher) -> Result<(), String> {
        for name in "run_create run_use run_show run_list run_current handover reset request_show task_create task_update task_list gate_create gate_list gate_resolve send reply check inbox ask worker_start worker_stop worker_release worker_abandon worker_keep_open allow_auto_close worker_activity worker_list worker_read worker_show worker_ack dispatch_show tick coordinator_stop crew approvals approvals_subscribe approvals_snapshot approvals_unsubscribe prompt approve deny delegated handoff_end teams.command teams.close trust.plan trust.apply trust.undo trust.entries".split_whitespace(){
 let method=if name.contains('.') {name.into()}else{format!("orch.{name}")};let scope=if name.starts_with("trust.")||name=="teams.close"{Scope::SettingsWrite}else{Scope::Workspace};d.register(&method,Method{scope,mobile:false,streaming:false,phases:vec![Phase::Orchestration]})?;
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
            _ => "storage_error",
        };
        if let Some(method) = r.method.strip_prefix("orch.") {
            if method.starts_with("approvals_") {
                let id = text("subscription")?;
                if method == "approvals_unsubscribe" {
                    return self.subscriptions.unsubscribe(session, id).map_err(code);
                }
                let entries = self.engine.call(a, "approvals", p).map_err(code)?;
                if method == "approvals_subscribe" {
                    self.subscriptions.subscribe(session, id).map_err(code)?
                }
                return Ok(json!(
                    self.subscriptions
                        .frames(session, id, entries.as_array().ok_or("bad_response")?)
                        .map_err(code)?
                ));
            }
            return match self.engine.call_until(a, method, p, cancel) {
                Err(_) if method == "crew" => Ok(
                    json!({"known":false,"message":"Connections are currently unknown","managed_by":[],"managing":[],"talking_with":[]}),
                ),
                res => res.map_err(code),
            };
        }
        match r.method.as_str() {
            "teams.command" => {
                let id = text("team")?;
                let team = self.teams.get(id).ok_or("not_found")?;
                let args: Vec<String> =
                    serde_json::from_value(p["argv"].clone()).map_err(|_| "invalid_argument")?;
                Ok(team.command(id, text("token")?, text("pane")?, &args, cancel))
            }
            "teams.close" => {
                Ok(json!({"closed":self.teams.get(text("team")?).ok_or("not_found")?.close()}))
            }
            "trust.entries" => Ok(json!(self.trust.entries())),
            "trust.plan" | "trust.apply" | "trust.undo" => {
                if p.get("yes").is_some() {
                    return Err("invalid_argument");
                }
                let apply = if r.method == "trust.plan" {
                    None
                } else {
                    p["apply"].as_str()
                };
                self.trust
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
