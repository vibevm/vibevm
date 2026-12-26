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
pub fn listen(state: &Path, runtime: Arc<dyn Runtime>) -> Result<Listener> {
    use std::io::Read;
    let root = state.to_owned();
    let routes = Mutex::new(BTreeMap::<String, (String, String, Option<String>)>::new());
    let pools = Mutex::new(BTreeMap::<(String, Option<String>), Arc<Mutex<Pool>>>::new());
    Listener::bind(
        state,
        Arc::new(move |r| {
            let refuse = || response(404, Value::Null);
            if r.path == "/health" {
                return response(200, json!({"ok":true}));
            }
            let Ok(c) = Catalog::access(&root, None) else {
                return response(503, Value::Null);
            };
            if r.path == "/mcp/connect" {
                let params = &r.body["params"];
                let connect = || -> Result<Value> {
                    ensure!(r.body["method"] == "mcp/connect" && !r.abort.revoked());
                    let id = params["id"].as_str().unwrap_or_default();
                    let agent = params["agent"].as_str().unwrap_or_default();
                    ensure!(valid(id) && valid(agent));
                    let workspace = runtime.workspace(params)?;
                    ensure!(
                        params["workspace"]
                            .as_str()
                            .is_none_or(|w| Some(w) == workspace.as_deref())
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
                            } => Ok(
                                json!({"program":program,"args":args,"env":resolve(&*runtime,entry)?}),
                            ),
                            _ => Ok(json!({"command":false})),
                        };
                    }
                    let mut nonce = [0; 32];
                    std::fs::File::open("/dev/urandom")?.read_exact(&mut nonce)?;
                    let path = format!("/servers/{:x}", Sha256::digest(nonce));
                    let mut table = routes.lock().unwrap();
                    ensure!(table.len() < 4096);
                    table.insert(path.clone(), (id.into(), agent.into(), workspace));
                    Ok(json!({"path":path}))
                };
                return response(
                    200,
                    json!({"jsonrpc":"2.0","id":r.body["id"],"result":connect().unwrap_or(Value::Null)}),
                );
            }
            let Some((id, agent, workspace)) = routes.lock().unwrap().get(&r.path).cloned() else {
                return refuse();
            };
            if r.delete {
                routes.lock().unwrap().remove(&r.path);
            }
            let pool = pools
                .lock()
                .unwrap()
                .entry((id.clone(), workspace.clone()))
                .or_default()
                .clone();
            let Some(entry) = c.entries.get(&id) else {
                pool.lock().unwrap().configure(None);
                return refuse();
            };
            if !active(entry, &agent, workspace.as_deref()) {
                if !entry.enabled {
                    pool.lock().unwrap().configure(None)
                }
                return refuse();
            }
            if let Transport::Command {
                program,
                args,
                shared: true,
            } = &entry.transport
            {
                let Ok(explicit) = resolve(&*runtime, entry) else {
                    return response(503, Value::Null);
                };
                let inherited = std::env::vars_os()
                    .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                    .collect();
                let env = sanitized(inherited, explicit, false, cfg!(windows));
                let expanded = program
                    .strip_prefix("~/")
                    .and_then(|p| env.get("HOME").map(|h| format!("{h}/{p}")));
                return pool.lock().unwrap().dispatch(
                    r,
                    expanded.as_deref().unwrap_or(program),
                    args,
                    &env,
                );
            }
            pool.lock().unwrap().configure(None);
            runtime.proxy(entry, r)
        }),
    )
}
