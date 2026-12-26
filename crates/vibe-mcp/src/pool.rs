#![deny(unsafe_code)]
//! One serialized pool per shared server. Stdio transport is supplied by the host launch seam.
use crate::listener::{Abort, Request, Response};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};
const STOP_BUDGET: Duration = Duration::from_millis(5_000);
pub trait Child: Send {
    /// Round trip on the child's stdio; cancellation must interrupt a pending read.
    fn exchange(&mut self, frame: &Value, abort: &Abort) -> anyhow::Result<Value>;
    /// Close stdin, terminate remaining process group and reap within this budget.
    fn stop(&mut self, budget: Duration);
}
pub fn fingerprint(command: &str, args: &[String], env: &BTreeMap<String, String>) -> [u8; 32] {
    Sha256::digest(serde_json::to_vec(&(command, args, env)).unwrap()).into()
}
use crate::catalog::{Catalog, Transport};
use std::sync::{Arc, Mutex, Weak};

/// The host catalog carries the L1 sharing decision. Scope is computed only
/// after the caller has authorized the workspace, never from request flags.
#[derive(Default)]
pub struct Pools {
    slots: BTreeMap<(u64, String, Option<String>), Weak<Mutex<Pool>>>,
}
impl Pools {
    pub fn acquire(
        &mut self,
        catalog: &Catalog,
        id: &str,
        workspace: Option<&str>,
    ) -> Arc<Mutex<Pool>> {
        let Some(Transport::Command { shared, .. }) = catalog.entries.get(id).map(|e| &e.transport)
        else {
            return Arc::default();
        };
        self.slots.retain(|_, slot| slot.strong_count() > 0);
        let scope = if *shared {
            None
        } else {
            workspace.map(str::to_owned)
        };
        let slot = self
            .slots
            .entry((catalog.revision, id.into(), scope))
            .or_default();
        let pool = slot.upgrade().unwrap_or_default();
        *slot = Arc::downgrade(&pool);
        pool
    }
}
#[derive(Default)]
pub struct Pool {
    key: Option<[u8; 32]>,
    child: Option<Box<dyn Child>>,
    handshake: Option<Value>,
    sessions: BTreeSet<String>,
    failed: Option<Instant>,
    counter: u64,
}
impl Drop for Pool {
    fn drop(&mut self) {
        self.stop()
    }
}
fn error(status: u16, message: &str) -> Response {
    Response {
        status,
        session: None,
        body: json!({"error":message}),
    }
}
impl Pool {
    pub fn configure(&mut self, key: Option<[u8; 32]>) {
        if self.key != key {
            self.stop();
            self.failed = None;
            self.key = key;
        }
    }
    fn stop(&mut self) {
        self.sessions.clear();
        self.handshake = None;
        if let Some(mut c) = self.child.take() {
            // Synchronous under the server lock: replacements cannot race the old child.
            c.stop(STOP_BUDGET)
        }
    }
    pub fn request(
        &mut self,
        r: Request,
        mut start: impl FnMut() -> anyhow::Result<Box<dyn Child>>,
    ) -> Response {
        if r.abort.revoked() {
            return error(401, "revoked");
        }
        if self.key.is_none() {
            return error(404, "not shared");
        }
        if let Some(id) = &r.session {
            if !self.sessions.contains(id) {
                return error(404, "session-gone");
            }
            if r.delete {
                self.sessions.remove(id);
                if self.sessions.is_empty() {
                    self.stop()
                }
                return Response {
                    status: 200,
                    session: None,
                    body: Value::Null,
                };
            }
        }
        let init = r.body["method"] == "initialize" && !r.delete;
        if !init && r.session.is_none() {
            return error(400, "no-session");
        }
        if init && r.session.is_some() {
            return error(400, "already initialized");
        }
        if self
            .failed
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return error(503, "unavailable");
        }
        for attempt in 0..=1 {
            if r.abort.revoked() {
                return error(401, "revoked");
            }
            if self.child.is_none() {
                match start() {
                    Ok(c) => self.child = Some(c),
                    Err(_) => break,
                }
            }
            let mut body = if init && self.handshake.is_some() {
                self.handshake.clone().unwrap()
            } else {
                if r.abort.revoked() {
                    return error(401, "revoked");
                }
                match self.child.as_mut().unwrap().exchange(&r.body, &r.abort) {
                    Ok(v) => v,
                    Err(_) => {
                        self.stop();
                        if init {
                            if attempt == 0 {
                                continue;
                            }
                            break;
                        }
                        return error(503, "child stopped");
                    }
                }
            };
            if r.abort.revoked() {
                if self.sessions.is_empty() {
                    self.stop()
                }
                return error(401, "revoked");
            }
            let mut session = None;
            if init {
                if !body["result"].is_object() {
                    self.stop();
                    break;
                }
                body["id"] = r.body["id"].clone();
                self.handshake = Some(body.clone());
                self.counter += 1;
                let id = self.counter.to_string();
                self.sessions.insert(id.clone());
                session = Some(id)
            }
            return Response {
                status: 200,
                session,
                body,
            };
        }
        self.failed = Some(Instant::now());
        error(503, "unavailable")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Mock;
    impl Child for Mock {
        fn stop(&mut self, _: Duration) {}
        fn exchange(&mut self, _: &Value, _: &Abort) -> anyhow::Result<Value> {
            Ok(json!({"id":1,"result":{}}))
        }
    }
    fn init() -> Request {
        Request {
            path: "/".into(),
            session: None,
            body: json!({"method":"initialize","id":1}),
            delete: false,
            abort: Abort::default(),
        }
    }
    #[test]
    fn shares_then_fences() {
        let mut p = Pool::default();
        p.configure(Some([1; 32]));
        let a = p.request(init(), || Ok(Box::new(Mock)));
        let b = p.request(init(), || panic!());
        assert_ne!(a.session, b.session);
        p.configure(Some([2; 32]));
        assert_eq!(
            p.request(
                Request {
                    session: a.session,
                    ..init()
                },
                || panic!()
            )
            .status,
            404
        );
        assert_eq!(p.request(init(), || anyhow::bail!("bad")).status, 503);
        assert_eq!(p.request(init(), || panic!()).status, 503);
    }
}

mod process;
