#![deny(unsafe_code)]
//! The engine calls Host synchronously inside its transaction. Keep PTY ownership on
//! the bridge thread; pass only requests and replies through a scoped channel.
use super::*;
use crate::orchestration::{self as orch, Error, Host, Launch};
use std::sync::mpsc::{Sender, channel};

enum Operation {
    Launch(String, String, Value, Sender<orch::Result<Launch>>),
    Stop(String, String, Sender<bool>),
    Observe(String, Sender<Option<Value>>),
}
struct Proxy(Sender<Operation>);
impl Host for Proxy {
    fn launch(&self, id: &str, brief: &str, p: &Value) -> orch::Result<Launch> {
        let (tx, rx) = channel();
        self.0
            .send(Operation::Launch(id.into(), brief.into(), p.clone(), tx))
            .map_err(|_| Error::Invalid("offline"))?;
        rx.recv().map_err(|_| Error::Invalid("offline"))?
    }
    fn stop(&self, id: &str, incarnation: &str) -> Vec<bool> {
        let (tx, rx) = channel();
        let _ = self
            .0
            .send(Operation::Stop(id.into(), incarnation.into(), tx));
        vec![rx.recv().unwrap_or(false)]
    }
    fn observe(&self, id: &str) -> Option<Value> {
        let (tx, rx) = channel();
        self.0.send(Operation::Observe(id.into(), tx)).ok()?;
        rx.recv().ok()?
    }
}
impl Bridge {
    fn spawn_worker(
        &mut self,
        dispatch: &str,
        brief: &str,
        p: &Value,
        calling_dir: Option<&str>,
    ) -> orch::Result<Launch> {
        let invalid = Error::Invalid("invalid_argument");
        let agent = p["agent"]
            .as_str()
            .and_then(crate::Tier1Agent::from_app)
            .ok_or(invalid)?;
        if p["host"].as_str().is_some_and(|s| s != "local")
            || p["worktree"].as_str().is_some_and(|s| s != "current")
            || p.get("model").is_some()
            || p.get("effort").is_some()
            || p.get("repo").is_some()
        {
            return Err(Error::Invalid("unsupported_placement"));
        }
        let cwd = calling_dir
            .or_else(|| p["cwd"].as_str())
            .ok_or(Error::Invalid("invalid_directory"))?;
        if self.host.admission.paused().is_some() {
            return Err(Error::Invalid("automation_paused"));
        }
        let prompt = format!("Dispatch {dispatch}: {brief}");
        let row = self
            .launch(&json!({"provider":agent.slug(),"cwd":cwd,"prompt":[prompt],"automated":true}))
            .map_err(Error::Invalid)?;
        let session = row["id"].as_str().ok_or(Error::Invalid("launch_failed"))?;
        let entry = self
            .live
            .get_mut(session)
            .ok_or(Error::Invalid("launch_failed"))?;
        entry.row["dispatch"] = json!(dispatch);
        Ok(Launch {
            session: session.into(),
            incarnation: orch::hash(&entry.token),
            flags: None,
        })
    }
    fn worker(&self, dispatch: &str) -> Option<String> {
        self.live
            .iter()
            .find(|(_, e)| e.row["dispatch"] == dispatch)
            .map(|(id, _)| id.clone())
    }
    pub(super) fn worker_request(&mut self, r: &Request) -> Result<Value, Code> {
        let mut work = self.work.take().ok_or("offline")?;
        let cwd = self
            .live
            .values()
            .find(|e| r.matches_launch(&e.token))
            .and_then(|e| e.row["cwd"].as_str())
            .map(String::from);
        let mut rpc = std::mem::take(&mut self.rpc);
        let (tx, rx) = channel();
        let previous = std::mem::replace(&mut work.engine.host, Box::new(Proxy(tx)));
        let mut launched = vec![];
        let (mut work, result) = std::thread::scope(|scope| {
            let auth = &rpc;
            let job = scope.spawn(move || {
                let result = work.dispatch(auth, r, &AtomicBool::new(false), |_, _| {});
                work.engine.host = previous;
                (work, result)
            });
            for op in rx {
                match op {
                    Operation::Launch(id, brief, p, reply) => {
                        let result = self.spawn_worker(&id, &brief, &p, cwd.as_deref());
                        if let Ok(l) = &result {
                            launched.push(l.session.clone())
                        }
                        let _ = reply.send(result);
                    }
                    Operation::Stop(id, inc, reply) => {
                        let stopped = self.worker(&id).is_some_and(|session| {
                            orch::hash(&self.live[&session].token) == inc
                                && self.host.close(&session, true).is_ok()
                                && self.host.session(&session).is_none()
                        });
                        let _ = reply.send(stopped);
                    }
                    Operation::Observe(id, reply) => {
                        let observation=self.worker(&id).and_then(|session|self.rpc_pty("vibe.pty.bind",&json!({"id":session})).ok()).map(|v|json!({"agent_alive":true,"terminal":v["screen"],"observed_ms":orch::now()}));
                        let _ = reply.send(observation);
                    }
                }
            }
            job.join().expect("work dispatcher panicked")
        });
        for id in launched {
            let token = &self.live[&id].token;
            if result.is_err() || rpc.tokens.launched(token).is_err() {
                let _ = self.host.close(&id, true);
            } else {
                work.bind(token, &id, false)
            }
        }
        self.rpc = rpc;
        self.work = Some(work);
        self.reap_with_tick(false);
        result
    }
}
