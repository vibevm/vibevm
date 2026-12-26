#![deny(unsafe_code)]
//! Single-writer display server. Only transport framing and PTY readers run off actor.
mod actor;
mod child;
mod wire;
use crate::{
    daemon::spawn::PtyCommandSpec, ipc::Listener, protocol::*, term::Grid, wm::ExclusiveZones,
};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread::{self, JoinHandle},
};
pub use wire::{Client, ClientEnd, Frame};

pub type Surfaces = BTreeMap<PaneId, Arc<Grid>>;
pub type Effects = (Vec<BusCommand>, ExclusiveZones);

pub trait ClientHostFactory: Send + 'static {
    fn shared_mouse(&self) -> bool {
        false
    }
    fn save_mouse(&mut self, _value: Option<bool>) -> io::Result<()> {
        Ok(())
    }
    fn snapshot(&self, _command: &[String]) {}
    fn mouse_preference(&mut self) -> Option<bool> {
        None
    }
    fn create(&mut self, client: ClientId) -> Box<dyn ClientHost>;
}
/// Invoked on the actor with detached values only. A failed host is retired.
pub trait ClientHost {
    fn clipboard(&mut self, _pane: PaneId, _enabled: bool, _write: Option<String>) {}
    fn render(&mut self, model: Arc<ModelSnapshot>, surfaces: Surfaces) -> Effects;
    fn event(&mut self, _input: &[u8], model: Arc<ModelSnapshot>, surfaces: Surfaces) -> Effects {
        self.render(model, surfaces)
    }
}

pub struct Server {
    pub endpoint: PathBuf,
    tx: mpsc::SyncSender<wire::Message>,
    actor: Option<JoinHandle<()>>,
    accept: Option<JoinHandle<()>>,
    #[cfg(windows)]
    interrupt: Box<dyn Fn() -> io::Result<()> + Send + Sync>,
}
impl Server {
    /// A relay must stop accepting clients even when no peer issued kill-server.
    pub fn is_finished(&self) -> bool {
        self.actor.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Each initial session gets one window and one live pane, numbered from 1.
    pub fn start(
        root: &Path,
        sessions: Vec<PtyCommandSpec>,
        factory: Box<dyn ClientHostFactory>,
    ) -> io::Result<Self> {
        Self::start_with_config(
            root,
            sessions,
            factory,
            crate::model::options::config_path(),
        )
    }
    /// Explicit file for embedded hosts and isolated test servers. None disables disk I/O.
    pub fn start_with_config(
        root: &Path,
        sessions: Vec<PtyCommandSpec>,
        factory: Box<dyn ClientHostFactory>,
        config: Option<PathBuf>,
    ) -> io::Result<Self> {
        Self::start_relay(root, sessions, factory, config, None)
    }
    /// A relay exposes a different protocol and endpoint to nested CLI clients.
    pub fn start_relay(
        root: &Path,
        sessions: Vec<PtyCommandSpec>,
        factory: Box<dyn ClientHostFactory>,
        config: Option<PathBuf>,
        public: Option<PathBuf>,
    ) -> io::Result<Self> {
        let listener = Listener::bind(root, &crate::nonce()?)?;
        let endpoint = listener.endpoint.clone();
        #[cfg(windows)]
        let interrupt = Box::new(listener.shutdown_handle());
        let (tx, rx) = mpsc::sync_channel(64);
        let (ready, started) = mpsc::channel();
        let path = public.unwrap_or_else(|| endpoint.clone());
        let actor =
            thread::Builder::new().name("mux-display".into()).spawn(
                move || match actor::Actor::new(&path, sessions, factory, config) {
                    Ok(mut server) => {
                        if ready.send(Ok(())).is_ok() {
                            server.run(rx)
                        }
                    }
                    Err(e) => {
                        let _ = ready.send(Err(e));
                    }
                },
            )?;
        started.recv().map_err(|_| io::ErrorKind::BrokenPipe)??;
        let sender = tx.clone();
        let accept = thread::Builder::new()
            .name("mux-listener".into())
            .spawn(move || wire::listen(listener, sender))?;
        Ok(Self {
            endpoint,
            tx,
            actor: Some(actor),
            accept: Some(accept),
            #[cfg(windows)]
            interrupt,
        })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.tx.send(wire::Message::Stop);
        if let Some(task) = self.actor.take() {
            let _ = task.join();
        }
        #[cfg(unix)]
        let _ = Listener::connect(&self.endpoint);
        #[cfg(windows)]
        let _ = (self.interrupt)();
        if let Some(task) = self.accept.take() {
            let _ = task.join();
        }
    }
}
