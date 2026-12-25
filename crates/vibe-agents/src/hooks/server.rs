#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#transport");
use super::*;
use std::{
    net::TcpListener,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Endpoint {
    pub port: u16,
    pub token: String,
    pub pid: u32,
    pub generation: String,
    pub version: String,
    pub transport: String,
    pub env: String,
    #[serde(skip)]
    pub path: PathBuf,
}
fn nonce() -> io::Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|_| io::Error::other("entropy unavailable"))?;
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    let s = format!("{:032x}", u128::from_be_bytes(b));
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &s[..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..]
    ))
}
type Sink = Box<dyn FnMut(Envelope) -> bool + Send>;
#[derive(Default)]
struct Queue {
    sink: Option<Sink>,
    held: Vec<Envelope>,
    size: usize,
}
impl Queue {
    fn deliver(&mut self, e: Envelope) -> bool {
        if !e.valid() {
            return false;
        }
        if let Some(s) = self.sink.as_mut() {
            return s(e);
        }
        let n = serde_json::to_vec(&e).map_or(LIMIT, |v| v.len());
        if self.size + n > 8 * LIMIT || self.held.len() >= 256 {
            return false;
        }
        self.size += n;
        self.held.push(e);
        true
    }
}
pub struct HookServer {
    state: PathBuf,
    endpoint: Option<Endpoint>,
    queue: Arc<Mutex<Queue>>,
    enabled: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}
impl HookServer {
    pub fn held(state: PathBuf) -> Self {
        Self {
            state,
            endpoint: None,
            queue: Default::default(),
            enabled: Arc::new(AtomicBool::new(true)),
            stopped: Default::default(),
            join: None,
        }
    }
    pub fn endpoint(&self) -> Option<&Endpoint> {
        self.endpoint.as_ref()
    }
    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Release)
    }
    pub fn attach(
        &self,
        mut sink: impl FnMut(Envelope) -> bool + Send + 'static,
    ) -> io::Result<()> {
        let mut q = self.queue.lock().map_err(|_| invalid())?;
        if self.endpoint.is_some() && self.enabled.load(Ordering::Acquire) {
            if let Err(err) = spool::drain(&self.state.join("spool"), |e| Ok(sink(e))) {
                if err.kind() == io::ErrorKind::WouldBlock {
                    eprintln!(
                        "vibe-agents: hook spool lock timed out during attach ({}): {err}",
                        self.state.display()
                    );
                } else {
                    return Err(err);
                }
            }
            for e in q.held.drain(..) {
                sink(e);
            }
        }
        q.size = 0;
        q.sink = Some(Box::new(sink));
        Ok(())
    }
    /// Trusted host transport only. The sink still verifies the launch fence.
    pub fn direct(&self, e: Envelope) -> bool {
        self.endpoint.is_some()
            && self.enabled.load(Ordering::Acquire)
            && self.queue.lock().is_ok_and(|mut q| q.deliver(e))
    }
    pub fn open(&mut self) -> io::Result<()> {
        if self.endpoint.is_some() || self.stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        private_dir(&self.state)?;
        let path = self.state.join("endpoint.json");
        regular(&path)?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let ep = Endpoint {
            port: listener.local_addr()?.port(),
            token: nonce()?,
            generation: nonce()?,
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").into(),
            transport: "http".into(),
            env: "local".into(),
            path: path.clone(),
        };
        if self.enabled.load(Ordering::Acquire)
            && let Some(s) = self.queue.lock().map_err(|_| invalid())?.sink.as_mut()
            && let Err(err) = spool::drain(&self.state.join("spool"), |e| Ok(s(e)))
        {
            if err.kind() == io::ErrorKind::WouldBlock {
                eprintln!(
                    "vibe-agents: hook spool lock timed out during open ({}): {err}",
                    self.state.display()
                );
            } else {
                return Err(err);
            }
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.state)?;
        serde_json::to_writer(&mut tmp, &ep)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        let (queue, enabled, stop, secret) = (
            self.queue.clone(),
            self.enabled.clone(),
            self.stopped.clone(),
            ep.token.clone(),
        );
        self.endpoint = Some(ep);
        self.join = Some(thread::spawn(move || {
            let mut handles: Vec<thread::JoinHandle<()>> = vec![];
            while !stop.load(Ordering::Acquire) {
                handles.retain(|h| !h.is_finished());
                if handles.len() < 16
                    && let Ok((mut socket, _)) = listener.accept()
                {
                    let (q, on, key, done) =
                        (queue.clone(), enabled.clone(), secret.clone(), stop.clone());
                    handles.push(thread::spawn(move || {
                        let receive = |e| {
                            if !done.load(Ordering::Acquire) && on.load(Ordering::Acquire) && let Ok(mut q) = q.lock() {
                                q.deliver(e);
                            }
                        };
                        if let Ok(code) = wire::request(&mut socket, &key, on.load(Ordering::Acquire), receive) {
                            let _ = socket.set_write_timeout(Some(Duration::from_millis(200)));
                            let reason = match code {204 => "No Content",403 => "Forbidden",_ => "Not Found"};
                            let _ = write!(socket, "HTTP/1.1 {code} {reason}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
                        }
                    }));
                } else {
                    thread::sleep(Duration::from_millis(3))
                }
            }
            for h in handles {
                let _ = h.join();
            }
        }));
        Ok(())
    }
    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
        if let Some(ep) = self.endpoint.take()
            && fs::read(&ep.path).is_ok_and(|v| {
                serde_json::from_slice::<Endpoint>(&v)
                    .is_ok_and(|other| other.generation == ep.generation)
            })
        {
            let _ = fs::remove_file(ep.path);
        }
    }
}
impl Drop for HookServer {
    fn drop(&mut self) {
        self.stop()
    }
}
