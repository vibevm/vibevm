#![deny(unsafe_code)]
use super::*;
use crate::launch_seam::{LaunchSpec, ProcessExecutor, ProcessHandle};
use std::collections::BTreeMap;
pub struct Launch {
    pub session: String,
    pub incarnation: String,
    pub flags: Option<Vec<String>>,
}
/// Implementations must verify incarnation before touching any live process.
pub trait Host: Send + Sync {
    fn launch(&self, id: &str, brief: &str, p: &Value) -> Result<Launch>;
    fn stop(&self, id: &str, incarnation: &str) -> Vec<bool>;
    fn observe(&self, _id: &str) -> Option<Value> {
        None
    }
}
pub(super) struct Offline;
impl Host for Offline {
    fn launch(&self, _: &str, _: &str, _: &Value) -> Result<Launch> {
        Err(Error::Invalid("offline"))
    }
    fn stop(&self, _: &str, _: &str) -> Vec<bool> {
        vec![false]
    }
}
/// The trusted planner resolves accounts, supported overrides and saved flags, not the RPC peer.
pub type Planner = fn(&str, &str, &Value) -> Result<(LaunchSpec, Option<Vec<String>>)>;
type Handles = BTreeMap<String, Vec<Box<dyn ProcessHandle>>>;
pub struct SeamHost {
    executor: Box<dyn ProcessExecutor>,
    plan: Planner,
    live: Mutex<Handles>,
    tails: Mutex<BTreeMap<String, std::sync::Arc<Mutex<Vec<u8>>>>>,
}
impl SeamHost {
    pub fn new(executor: Box<dyn ProcessExecutor>, plan: Planner) -> Self {
        Self {
            executor,
            plan,
            live: Mutex::default(),
            tails: Mutex::default(),
        }
    }
    pub fn helper(&self, id: &str, h: Box<dyn ProcessHandle>) -> Result<()> {
        self.live
            .lock()
            .map_err(|_| NO)?
            .get_mut(id)
            .ok_or(MISSING)?
            .push(h);
        Ok(())
    }
}
impl Host for SeamHost {
    fn launch(&self, id: &str, brief: &str, p: &Value) -> Result<Launch> {
        let (spec, saved) = (self.plan)(id, brief, p)?;
        if spec.host_target.0 != p["host"].as_str().unwrap_or("local")
            || spec.launch_token.is_empty()
        {
            return Err(NO);
        }
        let incarnation = hash(&spec.launch_token);
        let flags = saved.map(|s| saved_flags(&s));
        let mut live = self.live.lock().map_err(|_| NO)?;
        let mut handle = self
            .executor
            .spawn(spec)
            .map_err(|_| Error::Invalid("spawn_failed"))?;
        let buf = std::sync::Arc::new(Mutex::new(Vec::new()));
        self.tails
            .lock()
            .map_err(|_| NO)?
            .insert(id.into(), buf.clone());
        for mut stream in [handle.take_stdout(), handle.take_stderr()]
            .into_iter()
            .flatten()
        {
            let buf = buf.clone();
            std::thread::spawn(move || {
                let mut b = [0; 4096];
                while let Ok(n) = stream.read(&mut b) {
                    if n == 0 {
                        break;
                    }
                    let mut out = buf.lock().unwrap();
                    out.extend_from_slice(&b[..n]);
                    let excess = out.len().saturating_sub(65536);
                    out.drain(..excess);
                }
            });
        }
        live.insert(id.into(), vec![handle]);
        Ok(Launch {
            session: format!("worker:{id}"),
            incarnation,
            flags,
        })
    }
    fn stop(&self, id: &str, incarnation: &str) -> Vec<bool> {
        let Ok(mut live) = self.live.lock() else {
            return vec![false];
        };
        let Some(v) = live.get_mut(id) else {
            return vec![false];
        };
        if hash(v[0].launch_token()) != incarnation {
            return vec![false];
        }
        let results: Vec<_> = v
            .iter_mut()
            .map(|h| {
                matches!(h.alive(), Ok(false))
                    || (h.terminate().is_ok() && matches!(h.alive(), Ok(false)))
            })
            .collect();
        if results.iter().all(|b| *b) {
            live.remove(id);
        }
        results
    }
    fn observe(&self, id: &str) -> Option<Value> {
        let mut guard = self.live.lock().ok()?;
        let h = guard.get_mut(id)?.first_mut()?;
        let buf = self.tails.lock().ok()?.get(id)?.clone();
        let bytes = buf.lock().ok()?;
        let terminal = String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_string)
            .collect::<Vec<_>>();
        Some(json!({"agent_alive":h.alive().ok()?,"observed_ms":now(),"terminal":terminal}))
    }
}
pub fn saved_flags(args: &[String]) -> Vec<String> {
    args.iter()
        .take_while(|s| *s != "--")
        .filter(|s| s.starts_with('-'))
        .map(|s| {
            let f = s.split('=').next().unwrap_or("");
            if f.strip_prefix("--").is_some_and(|s| {
                s.split('-')
                    .all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase()))
            }) || f.len() == 2 && f.as_bytes()[1].is_ascii_alphabetic()
            {
                f.into()
            } else {
                "(redacted)".into()
            }
        })
        .collect()
}
