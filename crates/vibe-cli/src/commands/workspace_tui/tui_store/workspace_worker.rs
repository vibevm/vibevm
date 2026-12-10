//! The UI owns a bounded overflow batch; only this worker opens SQLite or projects JSON.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{
    dir_meta_cache::DirMeta,
    workspace_db::{self, SHADOW},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};

const CAP: usize = 128;
const POLL: Duration = Duration::from_millis(250);
const PROJECT: Duration = Duration::from_millis(500);
type Remote = Arc<Mutex<Option<Vec<DirMeta>>>>;
fn coalesce(batch: &mut Vec<DirMeta>, meta: DirMeta) {
    if let Some(i) = batch.iter().position(|old| old.path == meta.path) {
        batch.remove(i);
    } else if batch.len() == CAP {
        batch.remove(0);
    }
    batch.push(meta);
}
pub(crate) struct WorkspaceWorker {
    send: SyncSender<Vec<DirMeta>>,
    pending: Vec<DirMeta>,
    remote: Remote,
    stop: Arc<AtomicBool>,
    thread: Thread,
    done: Receiver<()>,
    final_batch: mpsc::Sender<Vec<DirMeta>>,
}
impl WorkspaceWorker {
    pub(crate) fn start(root: PathBuf) -> Option<Self> {
        let (send, receive) = mpsc::sync_channel(1);
        let (final_batch, final_rx) = mpsc::channel();
        let (complete, done) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let remote = Remote::default();
        let stopping = stop.clone();
        let reply = remote.clone();
        let handle = thread::Builder::new()
            .name("workspace-db".into())
            .spawn(move || {
                match workspace_db::open_workspace(&root, Default::default()) {
                    Ok(store) => run(store, receive, final_rx, &reply, &stopping),
                    Err(error) => {
                        tracing::warn!(%error, "workspace cache unavailable; using memory")
                    }
                }
                let _ = complete.send(());
            })
            .ok()?;
        Some(Self {
            send,
            pending: Vec::new(),
            final_batch,
            remote,
            stop,
            thread: handle.thread().clone(),
            done,
        })
    }
    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        match self.send.try_send(std::mem::take(&mut self.pending)) {
            Ok(()) => self.thread.unpark(),
            Err(TrySendError::Full(batch)) => self.pending = batch,
            Err(TrySendError::Disconnected(_)) => (),
        }
    }
    pub(crate) fn enqueue_upsert(&mut self, meta: DirMeta) {
        coalesce(&mut self.pending, meta);
        self.flush();
    }
    pub(crate) fn try_drain_remote(&mut self) -> Option<Vec<DirMeta>> {
        self.flush();
        self.remote.try_lock().ok()?.take()
    }
    fn signal_stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.thread.unpark();
    }
    pub(crate) fn shutdown_bounded(mut self, timeout: Duration) {
        let _ = self.final_batch.send(std::mem::take(&mut self.pending));
        self.signal_stop();
        let _ = self.done.recv_timeout(timeout);
    }
}
impl Drop for WorkspaceWorker {
    fn drop(&mut self) {
        self.signal_stop();
    }
}
fn run(
    mut store: jsonslug::Store,
    input: Receiver<Vec<DirMeta>>,
    final_rx: Receiver<Vec<DirMeta>>,
    reply: &Remote,
    stop: &AtomicBool,
) {
    let mut last_rev = 0;
    let mut dirty = store.projection_revision().ok().flatten() != store.revision().ok();
    let mut last_projection = None;
    let mut batch = Vec::new();
    loop {
        let stopping = stop.load(Ordering::Acquire);
        for rows in input.try_iter().chain(final_rx.try_iter()) {
            for row in rows {
                coalesce(&mut batch, row);
            }
        }
        if !batch.is_empty() {
            match workspace_db::upsert_batch(&mut store, &batch, Default::default()) {
                Ok(_) => {
                    batch.clear();
                    dirty = true;
                }
                Err(error) => tracing::warn!(%error, "workspace cache batch not saved"),
            }
        }
        if let Some((rev, mut rows)) = workspace_db::read_if_newer(&store, last_rev) {
            last_rev = rev;
            // Rows arrive oldest first. Older rows cannot survive the hot cache's count cap.
            rows.drain(..rows.len().saturating_sub(super::dir_meta_cache::LIMIT));
            if let Ok(mut slot) = reply.lock() {
                *slot = Some(rows);
            }
        }
        if dirty && (stopping || last_projection.is_none_or(|t: Instant| t.elapsed() >= PROJECT)) {
            let _ = store.project(last_rev, SHADOW, false);
            dirty = false;
            last_projection = Some(Instant::now());
        }
        if stopping {
            return;
        }
        thread::park_timeout(POLL);
    }
}
