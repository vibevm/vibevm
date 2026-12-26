#![deny(unsafe_code)]
//! Bounded HTTP JSON-RPC endpoint. Keep a Listener alive for the lifetime of the host.
pub(crate) mod storage;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use vibe_safefs::Project;
pub fn doctor(port: u16, ru: bool) -> String {
    if ru {
        format!("MCP-сервер: слушает 127.0.0.1:{port} · нужен токен")
    } else {
        format!("MCP server: listening on 127.0.0.1:{port} · token required")
    }
}
#[derive(Clone, Default)]
pub struct Abort(Arc<AtomicBool>);
impl Abort {
    pub fn revoked(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}
pub struct Request {
    pub path: String,
    pub session: Option<String>,
    pub body: Value,
    pub delete: bool,
    pub abort: Abort,
}
pub struct Response {
    pub status: u16,
    pub session: Option<String>,
    pub body: Value,
}
type Handler = dyn Fn(Request) -> Response + Send + Sync;
type Clients = Arc<Mutex<Vec<Arc<TcpStream>>>>;
pub struct Listener {
    pub port: u16,
    abort: Abort,
    clients: Clients,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.revoke();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
fn bind_loopback(target: Ipv4Addr) -> std::io::Result<TcpListener> {
    if target != Ipv4Addr::LOCALHOST {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    TcpListener::bind((target, 0))
}
pub(crate) fn entropy() -> Result<[u8; 32]> {
    let mut random = [0; 32];
    #[cfg(unix)]
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    #[cfg(not(unix))]
    for chunk in random.chunks_exact_mut(8) {
        // This getrandom adapter reports OS failures as the all-ones sentinel.
        let word = vibe_registry::spot::pacing::system_entropy();
        ensure!(word != u64::MAX, "OS entropy unavailable");
        chunk.copy_from_slice(&word.to_ne_bytes());
    }
    Ok(random)
}
impl Listener {
    pub fn revoke(&self) {
        self.abort.0.store(true, Ordering::Release);
        for s in self.clients.lock().unwrap().iter() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    pub fn bind(state: &Path, handler: Arc<Handler>) -> Result<Self> {
        Self::bind_with_entropy(state, handler, entropy()?)
    }
    /// The platform adapter must supply 32 fresh OS-random bytes for each binding.
    pub fn bind_with_entropy(
        state: &Path,
        handler: Arc<Handler>,
        random: [u8; 32],
    ) -> Result<Self> {
        let socket = bind_loopback(Ipv4Addr::LOCALHOST)?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let token = format!("{:x}", Sha256::digest(random));
        let dir = storage::directory(state, true)?;
        let lease = storage::lock(&dir, "listener.lock")?;
        let project = Project::open(dir.path())?;
        storage::write(
            &project,
            &dir,
            "listener.json",
            &serde_json::to_vec(&json!({"port":port,"token":token}))?,
        )?;
        let abort = Abort::default();
        let clients = Clients::default();
        let stop = abort.clone();
        let active = clients.clone();
        let task = thread::Builder::new().spawn(move || {
            let _lease = lease;
            while !stop.revoked() {
                match socket.accept() {
                    Ok((s, _)) => {
                        let s = Arc::new(s);
                        let mut list = active.lock().unwrap();
                        list.retain(|c| Arc::strong_count(c) > 1);
                        if list.len() >= 32 || stop.revoked() {
                            continue;
                        }
                        list.push(s.clone());
                        let h = handler.clone();
                        let a = stop.clone();
                        let t = token.clone();
                        let _ = thread::Builder::new().spawn(move || {
                            let _ = serve(&s, &t, a, &h);
                            let _ = s.shutdown(Shutdown::Both);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(_) => break,
                }
            }
            // Remove discovery while we still hold the exclusive publication lease.
            let _ = project.remove_file_in(&dir, "listener.json");
        })?;
        Ok(Self {
            port,
            clients,
            abort,
            thread: Some(task),
        })
    }
}
fn matches_token(actual: &str, token: &str) -> bool {
    let bytes = actual.as_bytes();
    if bytes.len() != token.len() {
        return false;
    }
    let mut delta = 0u8;
    for (a, b) in bytes.iter().zip(token.bytes()) {
        delta |= std::hint::black_box(*a ^ b);
    }
    delta == 0
}
fn send(mut s: &TcpStream, r: Response) -> Result<()> {
    let data = serde_json::to_vec(&r.body)?;
    let mut session = String::new();
    if let Some(id) = r.session {
        ensure!(id.bytes().all(|c| c.is_ascii_graphic()));
        session = format!("Mcp-Session-Id: {id}\r\n")
    }
    write!(
        s,
        "HTTP/1.1 {} {}\r\n{session}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        r.status,
        match r.status {
            200 => "OK",
            401 => "Unauthorized",
            404 => "Not Found",
            _ => "Response",
        },
        data.len()
    )?;
    s.write_all(&data)?;
    Ok(())
}
fn serve(mut s: &TcpStream, token: &str, abort: Abort, h: &Arc<Handler>) -> Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut bytes = Vec::new();
    let started = std::time::Instant::now();
    while !bytes.ends_with(b"\r\n\r\n") {
        ensure!(bytes.len() < 16384 && started.elapsed() < Duration::from_secs(5));
        let mut b = [0];
        s.read_exact(&mut b)?;
        bytes.push(b[0]);
    }
    let mut lines = std::str::from_utf8(&bytes)?.lines();
    let mut first = lines.next().unwrap_or_default().split_whitespace();
    let method = first.next().unwrap_or_default();
    let path = first.next().unwrap_or_default();
    let mut headers = std::collections::BTreeMap::new();
    for l in lines.filter(|x| !x.is_empty()) {
        let (k, v) = l.split_once(':').ok_or_else(|| anyhow::anyhow!("header"))?;
        ensure!(headers.insert(k.to_ascii_lowercase(), v.trim()).is_none());
    }
    if abort.revoked()
        || !headers
            .get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .is_some_and(|v| matches_token(v, token))
    {
        return send(
            s,
            Response {
                status: 401,
                session: None,
                body: Value::Null,
            },
        );
    }
    ensure!(matches!(method, "POST" | "DELETE") && !headers.contains_key("transfer-encoding"));
    let n = headers
        .get("content-length")
        .unwrap_or(&"0")
        .parse::<usize>()?;
    ensure!(n <= 4 * 1024 * 1024);
    let mut raw = vec![0; n];
    s.read_exact(&mut raw)?;
    let delete = method == "DELETE";
    let body: Value = if delete {
        Value::Null
    } else if let Ok(v) = serde_json::from_slice(&raw) {
        v
    } else {
        return send(
            s,
            Response {
                status: 400,
                session: None,
                body: json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            },
        );
    };
    let agy = path.split(['?', '&']).any(|x| x == "agent=agy") && body["method"] == "tools/list";
    ensure!(!abort.revoked());
    let mut r = h(Request {
        path: path.into(),
        session: headers.get("mcp-session-id").map(|v| v.to_string()),
        body,
        delete,
        abort: abort.clone(),
    });
    ensure!(!abort.revoked());
    if agy && let Some(tools) = r.body.pointer_mut("/result/tools") {
        normalize(tools)
    }
    send(s, r)
}
pub fn normalize(v: &mut Value) {
    match v {
        Value::Object(o) => {
            if o.get("type").and_then(Value::as_str) == Some("array") {
                o.entry("items").or_insert(json!({}));
            }
            for v in o.values_mut() {
                normalize(v)
            }
        }
        Value::Array(a) => a.iter_mut().for_each(normalize),
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn refuses_non_loopback_bind_targets() {
        for target in [
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::new(192, 0, 2, 1),
            Ipv4Addr::new(127, 0, 0, 2),
        ] {
            assert_eq!(
                bind_loopback(target).unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        }
        let socket = bind_loopback(Ipv4Addr::LOCALHOST).unwrap();
        assert_eq!(socket.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
    }
    #[test]
    fn token_required() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt as _;
        #[cfg(unix)]
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let server = Listener::bind(
            dir.path(),
            Arc::new(|_| Response {
                status: 200,
                session: None,
                body: json!({"ok":true}),
            }),
        )
        .unwrap();
        let info: Value =
            serde_json::from_slice(&fs::read(dir.path().join("mcp/listener.json")).unwrap())
                .unwrap();
        let client = crate::bridge::local::Local::open(dir.path(), "/");
        assert!(client.is_ok());
        #[cfg(unix)]
        for (name, mode) in [("mcp", 0o700), ("mcp/listener.json", 0o600)] {
            assert_eq!(
                dir.path()
                    .join(name)
                    .metadata()
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                mode
            );
        }
        let wrong = if info["token"] == "0".repeat(64) {
            "1"
        } else {
            "0"
        }
        .repeat(64);
        for (token, payload, status) in [
            (wrong.as_str(), "{}", 401),
            ("", "{}", 401),
            ("bad", "{}", 401),
            (info["token"].as_str().unwrap(), "x", 400),
            (info["token"].as_str().unwrap(), "{}", 200),
        ] {
            let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
            let auth = if token.is_empty() {
                String::new()
            } else {
                format!("Authorization: Bearer {token}\r\n")
            };
            write!(
                s,
                "POST / HTTP/1.1\r\n{auth}Content-Length: {}\r\n\r\n{payload}",
                payload.len()
            )
            .unwrap();
            let mut output = String::new();
            s.read_to_string(&mut output).unwrap();
            assert!(output.starts_with(&format!("HTTP/1.1 {status}")));
        }
    }
}
