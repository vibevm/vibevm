#![deny(unsafe_code)]
//! Share one service across views. Release each ticket with `cancel`, even after Ready.
use super::blame::{self, BlameCache, BlameOptions, BlameReport, BlameTarget, Control, Key};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlameRequest {
    pub root: PathBuf,
    pub path: PathBuf,
    pub target: BlameTarget,
    pub options: BlameOptions,
}
impl BlameRequest {
    pub fn new(root: impl Into<PathBuf>, path: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            path: path.into(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlameTicket(u64);
#[derive(Clone, Debug)]
pub enum BlameProgress {
    Pending {
        elapsed_ms: u64,
        lines_parsed: usize,
    },
    Ready(Arc<BlameReport>),
    Failed(String),
    Cancelled,
}

type Reply = Result<(Key, Arc<BlameReport>), String>;
struct Job {
    request: BlameRequest,
    start: Instant,
    control: Arc<Control>,
    receiver: Receiver<Reply>,
    result: Option<BlameProgress>,
    handle: Option<JoinHandle<()>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.control.cancel();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
#[derive(Default)]
struct State {
    epoch: u64,
    subscriptions: HashMap<BlameTicket, u64>,
    jobs: HashMap<u64, Job>,
    // Fast path for fully pinned requests only. Symbolic refs must be resolved again.
    pinned: HashMap<BlameRequest, Key>,
}
#[derive(Default)]
pub struct BlameService {
    state: Mutex<State>,
    cache: Arc<Mutex<BlameCache>>,
}
fn pinned(req: &BlameRequest) -> bool {
    let full = |s: &String| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit());
    req.options.ignore_revs.iter().all(full)
        && match &req.target {
            BlameTarget::Revision(r) => full(r),
            BlameTarget::ReverseRange { base, tip } => full(base) && full(tip),
        }
}
impl BlameService {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            cache: Arc::new(Mutex::new(BlameCache::new(capacity))),
            ..Self::default()
        }
    }
    pub fn cache_len(&self) -> usize {
        self.cache.lock().unwrap().len()
    }
    /// Call on config/mailmap changes; invalidate subscriptions before joining workers.
    pub fn invalidate(&self) {
        let mut state = self.state.lock().unwrap();
        state.subscriptions.clear();
        state.pinned.clear();
        self.cache.lock().unwrap().clear();
        let jobs = std::mem::take(&mut state.jobs);
        drop(state);
        drop(jobs);
    }
    pub fn request(&self, req: BlameRequest) -> BlameTicket {
        let mut state = self.state.lock().unwrap();
        state.epoch += 1;
        let epoch = state.epoch;
        let ticket = BlameTicket(epoch);
        if let Some(id) = state
            .jobs
            .iter()
            .find_map(|(&id, j)| (j.request == req && j.result.is_none()).then_some(id))
        {
            state.subscriptions.insert(ticket, id);
            return ticket;
        }
        let control = Arc::new(Control::default());
        let (sender, receiver) = mpsc::sync_channel(1);
        let start = Instant::now();
        let mut handle = None;
        let mut result = state
            .pinned
            .get(&req)
            .and_then(|k| self.cache.lock().unwrap().get(k))
            .map(BlameProgress::Ready);
        if result.is_none() {
            let ctl = control.clone();
            let cache = self.cache.clone();
            let r = req.clone();
            match thread::Builder::new().name("blame".into()).spawn(move || {
                let reply =
                    blame::resolve(&r.root, &r.path, &r.target, &r.options).and_then(|key| {
                        let hit = cache.lock().unwrap().get(&key);
                        let report = match hit {
                            Some(report) => report,
                            None => Arc::new(blame::run(&r.root, &key, &ctl)?),
                        };
                        Ok((key, report))
                    });
                let _ = sender.send(reply);
            }) {
                Ok(h) => handle = Some(h),
                Err(e) => result = Some(BlameProgress::Failed(e.to_string())),
            }
        }
        state.jobs.insert(
            epoch,
            Job {
                request: req,
                start,
                control,
                receiver,
                result,
                handle,
            },
        );
        state.subscriptions.insert(ticket, epoch);
        ticket
    }
    /// Pending counts are coalesced atomically; the single terminal slot is per job
    /// epoch. A late reply cannot reach a replacement job, even for the same path.
    pub fn poll(&self, ticket: BlameTicket) -> BlameProgress {
        let mut state = self.state.lock().unwrap();
        let State {
            subscriptions,
            jobs,
            pinned: aliases,
            ..
        } = &mut *state;
        let Some(job) = subscriptions.get(&ticket).and_then(|id| jobs.get_mut(id)) else {
            return BlameProgress::Cancelled;
        };
        if let Some(progress) = &job.result {
            return progress.clone();
        }
        let progress = match job.receiver.try_recv() {
            Ok(Ok((key, report))) => {
                let mut cache = self.cache.lock().unwrap();
                cache.put(key.clone(), report.clone());
                if pinned(&job.request) {
                    if aliases.len() >= cache.len() {
                        aliases.clear();
                    }
                    if !cache.is_empty() {
                        aliases.insert(job.request.clone(), key);
                    }
                }
                BlameProgress::Ready(report)
            }
            Ok(Err(reason)) => BlameProgress::Failed(reason),
            Err(TryRecvError::Disconnected) => BlameProgress::Failed("blame worker stopped".into()),
            Err(TryRecvError::Empty) => {
                return BlameProgress::Pending {
                    elapsed_ms: job.start.elapsed().as_millis() as u64,
                    lines_parsed: job.control.parsed.load(Ordering::Relaxed),
                };
            }
        };
        job.result = Some(progress.clone());
        progress
    }
    pub fn cancel(&self, ticket: BlameTicket) {
        let mut state = self.state.lock().unwrap();
        let Some(id) = state.subscriptions.remove(&ticket) else {
            return;
        };
        if !state.subscriptions.values().any(|&v| v == id) {
            let job = state.jobs.remove(&id);
            drop(state);
            drop(job);
        }
    }
}
