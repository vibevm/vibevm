#![deny(unsafe_code)]
//! Host-side listener adapter. Authority and credential resolution remain host operations.
use super::*;
use crate::{
    bridge::{Env, sanitized},
    listener::{Listener, Request, Response},
    pool::Pool,
};
use std::sync::{Arc, Mutex};

pub trait Runtime: Send + Sync + 'static {
    /// Reject ambiguous folders, validate session/bot authority and map cwd to workspace.
    fn workspace(&self, params: &Value) -> Result<Option<String>>;
    fn credential(&self, reference: &str) -> Result<String>;
    fn proxy(&self, entry: &Entry, request: Request) -> Response;
}
fn response(status: u16, body: Value) -> Response {
    Response {
        status,
        body,
        session: None,
    }
}
fn resolve(runtime: &dyn Runtime, entry: &Entry) -> Result<Env> {
    entry
        .credential_refs
        .iter()
        .map(|(k, r)| Ok((k.clone(), runtime.credential(r)?)))
        .collect()
}
fn active(entry: &Entry, agent: &str, workspace: Option<&str>) -> bool {
    entry.enabled
        && !entry.disabled_agents.contains(agent)
        && entry
            .included
            .as_ref()
            .is_none_or(|ids| workspace.is_some_and(|w| ids.contains(w)))
        && !workspace.is_some_and(|w| entry.excluded.contains(w))
        && entry
            .workspace
            .as_deref()
            .is_none_or(|w| Some(w) == workspace)
}
/// Mount on the single private loopback endpoint. A route is bound to the workspace
/// and agent authorized by the initial connect, not to caller-supplied path segments.

#[cfg(unix)]
fn nonce() -> Result<String> {
    use std::io::Read;
    let mut bytes = [0; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

#[cfg(unix)]
mod routes {
    use super::*;
    use std::time::{Duration, Instant};

    pub(super) struct Route {
        id: String,
        agent: String,
        workspace: Option<String>,
        pool: Arc<Mutex<Pool>>,
        session: Option<(String, Option<String>)>,
        last: Instant,
        closed: bool,
        revision: u64,
    }
    #[derive(Default)]
    struct Table {
        routes: BTreeMap<String, Arc<Mutex<Route>>>,
        shared: BTreeMap<(String, Option<String>), std::sync::Weak<Mutex<Pool>>>,
    }
    type Routes = Mutex<Table>;

    impl Route {
        fn expire(&mut self) {
            if let Some((_, Some(session))) = self.session.take() {
                self.pool.lock().unwrap().request(
                    Request {
                        path: String::new(),
                        session: Some(session),
                        body: Value::Null,
                        delete: true,
                        abort: Default::default(),
                    },
                    || anyhow::bail!("expired"),
                );
            }
        }
    }
    impl Drop for Route {
        fn drop(&mut self) {
            self.expire();
        }
    }
    const IDLE: Duration = Duration::from_secs(30 * 60);

    fn connect(runtime: &dyn Runtime, c: &Catalog, routes: &Routes, r: &Request) -> Result<Value> {
        ensure!(r.body["method"] == "mcp/connect" && !r.abort.revoked());
        let params = &r.body["params"];
        let id = params["id"].as_str().unwrap_or_default();
        let agent = params["agent"].as_str().unwrap_or_default();
        ensure!(valid(id) && valid(agent));
        let workspace = runtime.workspace(params)?;
        ensure!(workspace.as_deref().is_none_or(valid));
        ensure!(
            params["workspace"].is_null()
                || params["workspace"].as_str() == workspace.as_deref() && workspace.is_some()
        );
        ensure!(params["outside"] != true || workspace.is_none());
        let entry = c
            .entries
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("unknown server"))?;
        ensure!(active(entry, agent, workspace.as_deref()));
        if params["command"] == true {
            return match &entry.transport {
                Transport::Command {
                    program,
                    args,
                    shared: false,
                } => {
                    let env = resolve(runtime, entry)?;
                    ensure!(env.iter().all(|(k, v)| !k.is_empty()
                        && !k.contains("=")
                        && !k.contains(char::from(0))
                        && !v.contains(char::from(0))));
                    Ok(json!({"program":program,"args":args,"env":env}))
                }
                _ => Ok(json!({"command":false})),
            };
        }
        let path = format!("/servers/{}", nonce()?);
        let mut table = routes.lock().unwrap();
        table.routes.retain(|_, slot| {
            slot.try_lock()
                .map_or(true, |s| !s.closed && s.last.elapsed() < IDLE * 2)
        });
        ensure!(table.routes.len() < 4096);
        let pool = if matches!(entry.transport, Transport::Command { shared: true, .. }) {
            table.shared.retain(|_, pool| pool.strong_count() > 0);
            let handle = table
                .shared
                .entry((id.into(), workspace.clone()))
                .or_default();
            let pool = handle.upgrade().unwrap_or_default();
            *handle = Arc::downgrade(&pool);
            pool
        } else {
            Arc::default()
        };
        table.routes.insert(
            path.clone(),
            Arc::new(Mutex::new(Route {
                id: id.into(),
                agent: agent.into(),
                workspace,
                pool,
                session: None,
                last: Instant::now(),
                closed: false,
                revision: c.revision,
            })),
        );
        Ok(json!({"path":path}))
    }

    fn dispatch(runtime: &dyn Runtime, entry: &Entry, pool: &Mutex<Pool>, r: Request) -> Response {
        let Transport::Command { program, args, .. } = &entry.transport else {
            return runtime.proxy(entry, r);
        };
        let Ok(explicit) = resolve(runtime, entry) else {
            return response(503, Value::Null);
        };
        let inherited = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        let env = sanitized(inherited, explicit, false, cfg!(windows));
        let expanded = program
            .strip_prefix("~/")
            .and_then(|p| env.get("HOME").map(|h| format!("{h}/{p}")));
        pool.lock()
            .unwrap()
            .dispatch(r, expanded.as_deref().unwrap_or(program), args, &env)
    }

    pub(super) fn listen(state: &Path, runtime: Arc<dyn Runtime>) -> Result<Listener> {
        let root = state.to_owned();
        let routes = Routes::default();
        Listener::bind(
            state,
            Arc::new(move |mut r| {
                let refuse = || response(404, Value::Null);
                if r.path == "/health" && !r.delete {
                    return response(200, json!({"ok":true}));
                }
                let Ok(c) = Catalog::access(&root, None) else {
                    return response(503, Value::Null);
                };
                if r.path == "/mcp/connect" && !r.delete && r.session.is_none() {
                    let result = connect(&*runtime, &c, &routes, &r).unwrap_or(Value::Null);
                    return response(
                        200,
                        json!({"jsonrpc":"2.0","id":r.body["id"],"result":result}),
                    );
                }
                let Some(slot) = routes.lock().unwrap().routes.get(&r.path).cloned() else {
                    return refuse();
                };
                let mut route = slot.lock().unwrap();
                if route.closed || r.abort.revoked() {
                    return refuse();
                }
                let Some(entry) = c
                    .entries
                    .get(&route.id)
                    .filter(|e| active(e, &route.agent, route.workspace.as_deref()))
                else {
                    route.closed = true;
                    route.expire();
                    return refuse();
                };
                let init = !r.delete && r.body["method"] == "initialize";
                if route.last.elapsed() >= IDLE || route.revision != c.revision {
                    route.expire();
                    route.revision = c.revision;
                }
                let local = if init {
                    if route.session.is_some() || r.session.is_some() || r.body.get("id").is_none()
                    {
                        return refuse();
                    }
                    let Ok(id) = nonce() else {
                        return response(503, Value::Null);
                    };
                    Some(id)
                } else {
                    let Some((local, upstream)) = &route.session else {
                        return refuse();
                    };
                    if r.session.as_ref() != Some(local) {
                        return refuse();
                    }
                    r.session = upstream.clone();
                    None
                };
                route.last = Instant::now();
                let delete = r.delete;
                let mut reply = dispatch(&*runtime, entry, &route.pool, r);
                let upstream = reply.session.take();
                if delete {
                    route.closed = true;
                    route.session = None;
                } else if reply.status == 404 {
                    route.session = None;
                } else if let Some(id) = local
                    && reply.status == 200
                    && reply.body["result"].is_object()
                {
                    route.session = Some((id.clone(), upstream));
                    reply.session = Some(id);
                }
                reply
            }),
        )
    }
}
#[cfg(unix)]
pub fn listen(state: &Path, runtime: Arc<dyn Runtime>) -> Result<Listener> {
    routes::listen(state, runtime)
}

#[cfg(all(test, unix))]
mod tests;
