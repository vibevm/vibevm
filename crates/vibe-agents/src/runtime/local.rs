#![deny(unsafe_code)]
use super::bridge::{Bridge, nonce};
use crate::{
    daemon::admission::Limit,
    state_api::{
        private,
        store::Profile,
        transport::{Framing, Listener},
    },
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufReader},
    path::{Path, PathBuf},
};
/// An authenticated host failure, retained without rewriting its wire envelope.
#[derive(Debug)]
pub struct HostFailure(pub Value);
impl std::fmt::Display for HostFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            self.0["error"]["message"]
                .as_str()
                .or_else(|| self.0["error"]["code"].as_str())
                .unwrap_or("host failure")
        )
    }
}
impl std::error::Error for HostFailure {}
const WIRE: Framing = Framing::Length;
#[derive(serde::Serialize, serde::Deserialize)]
struct Discovery {
    endpoint: PathBuf,
    token: String,
}
pub fn recovery(root: &Path) -> String {
    if !root.join("agents-state.db").exists() && !root.join("agents-state.authority").exists() {
        return "not initialized".into();
    }
    match Profile::read_only(root, "local") {
        Ok(s) if s.damaged.is_empty() => "healthy".into(),
        Ok(s) => format!("repair required: {:?}", s.damaged),
        Err(e) => format!("recovery required: {e}"),
    }
}
pub fn call(
    root: &Path,
    socket: Option<&Path>,
    method: &str,
    mut params: Value,
) -> io::Result<Value> {
    private(root)?;
    let path = root.join("runtime.json");
    if !path.symlink_metadata()?.is_file() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let d: Discovery = serde_json::from_slice(&fs::read(path)?)?;
    if socket.is_some_and(|s| s != d.endpoint) {
        return Err(io::ErrorKind::NotFound.into());
    }
    let mut stream = Listener::connect(&d.endpoint)?;
    if method == "vibe.pty.bind"
        && let Some(map) = params.as_object_mut()
        && let (Ok(parent), Ok(pane)) = (
            std::env::var("VIBE_MUX_PARENT_ID"),
            std::env::var("VIBE_MUX_PANE"),
        )
    {
        map.insert("parent_id".into(), parent.into());
        map.insert("pane".into(), pane.into());
    }
    let id = nonce()?;
    let token = std::env::var("VIBE_AGENT_LAUNCH_TOKEN").unwrap_or(d.token);
    WIRE.send(
        &mut stream,
        &json!({"id":id,"method":method,"params":params,"authToken":token}),
    )?;
    let v = WIRE.receive(BufReader::new(stream))?;
    if v["id"] != id {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if v["ok"] != true {
        return Err(io::Error::other(HostFailure(v)));
    }
    Ok(v["result"].clone())
}
#[cfg(unix)]
struct Alias(PathBuf, u64);
#[cfg(unix)]
impl Drop for Alias {
    fn drop(&mut self) {
        use std::os::unix::fs::MetadataExt;
        if self.0.symlink_metadata().is_ok_and(|m| m.ino() == self.1) {
            let _ = fs::remove_file(&self.0);
        }
    }
}
pub fn serve(root: &Path, socket: Option<&Path>) -> io::Result<()> {
    let _profile = Profile::open(root, "local").map_err(io::Error::other)?;
    #[allow(unused_mut)]
    let mut listener = Listener::bind(root, "live")?;
    #[cfg(unix)]
    let _alias = if let Some(path) = socket {
        use std::os::unix::fs::MetadataExt;
        private(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let ino = listener.endpoint.symlink_metadata()?.ino();
        fs::hard_link(&listener.endpoint, path)?;
        Some(Alias(path.into(), ino))
    } else {
        None
    };
    #[cfg(windows)]
    if socket.is_some() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let d = Discovery {
        endpoint: socket.unwrap_or(&listener.endpoint).into(),
        token: nonce()?,
    };
    let state_dir = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut b = Bridge::new_with_state(state_dir, &d.token, Limit::environment()?)?;
    b.receipts = Some(root.into());
    b.configure_transfer_store(state_dir)?;
    let bridge = std::sync::Arc::new(std::sync::Mutex::new(b));
    // Blocking accept must not keep an exited session's files or power lease alive.
    let weak = std::sync::Arc::downgrade(&bridge);
    std::thread::Builder::new()
        .name("session-reaper".into())
        .spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Some(bridge) = weak.upgrade() else { break };
                let Ok(mut b) = bridge.lock() else { break };
                b.reap();
            }
        })?;
    let file = root.join("runtime.json");
    let tmp = tempfile::NamedTempFile::new_in(root)?;
    serde_json::to_writer(tmp.as_file(), &d)?;
    tmp.persist(&file)?;
    loop {
        let mut stream = match listener.accept() {
            Ok(s) => s,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied
                        | io::ErrorKind::Interrupted
                        | io::ErrorKind::ConnectionAborted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        };
        let Ok(frame) = WIRE.receive(BufReader::new(&mut stream)) else {
            continue;
        };
        let Ok(r) = serde_json::from_value(frame) else {
            continue;
        };
        let mut b = bridge
            .lock()
            .map_err(|_| io::Error::other("runtime unavailable"))?;
        let response = b.dispatch(r);
        let stopping = b.stopping;
        drop(b);
        let _ = WIRE.send(&mut stream, &response);
        if stopping {
            break;
        }
    }
    fs::remove_file(file)
}
