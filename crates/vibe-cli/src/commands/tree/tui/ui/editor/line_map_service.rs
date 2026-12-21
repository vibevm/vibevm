#![deny(unsafe_code)]
//! One active document per service. Bounded mailboxes retain only the last
//! request and result, including when a previous comparison is still running.
use super::line_map::{CompareBase, LineMap, LineMapKey};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub struct LineMapRequest {
    pub base: CompareBase,
    pub key: LineMapKey,
    pub old_text: Arc<str>,
    pub new_text: Arc<str>,
    pub show_anyway: bool,
}
#[derive(Default)]
struct Mailbox {
    generation: u64,
    request: Option<(LineMapRequest, Option<ropey::Rope>)>,
    result: Option<LineMap>,
}
pub struct LineMapService {
    debounce: Duration,
    pending: Option<(Instant, LineMapRequest)>,
    snapshot: Option<ropey::Rope>,
    latest: Option<LineMapKey>,
    mailbox: Arc<Mutex<Mailbox>>,
    wake: Option<mpsc::SyncSender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Default for LineMapService {
    fn default() -> Self {
        Self::new(Duration::from_millis(200))
    }
}
impl LineMapService {
    pub fn new(debounce: Duration) -> Self {
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let inbox = mailbox.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            while rx.recv().is_ok() {
                let (generation, (mut req, snapshot)) = {
                    let mut m = inbox.lock().unwrap();
                    let Some(req) = m.request.take() else {
                        continue;
                    };
                    (m.generation, req)
                };
                if let Some(snapshot) = snapshot {
                    req.new_text = snapshot.to_string().into();
                }
                let result = LineMap::compute(
                    req.base,
                    req.key,
                    &req.old_text,
                    &req.new_text,
                    req.show_anyway,
                );
                let mut m = inbox.lock().unwrap();
                if generation == m.generation {
                    m.result = Some(result);
                }
            }
        });
        Self {
            debounce,
            pending: None,
            snapshot: None,
            latest: None,
            mailbox,
            wake: Some(wake),
            worker: Some(worker),
        }
    }
    pub fn schedule(&mut self, req: LineMapRequest, now: Instant) {
        self.snapshot = None;
        self.latest = Some(req.key.clone());
        self.pending = Some((now + self.debounce, req));
        // Invalidate immediately, even during debounce and on same-key retries
        // (e.g. Show anyway after a soft limit).
        let mut m = self.mailbox.lock().unwrap();
        m.generation = m.generation.wrapping_add(1);
        m.request = None;
        m.result = None;
    }
    /// Keep a cheap persistent snapshot during typing, flatten only after the pause.
    pub fn schedule_rope(&mut self, req: LineMapRequest, rope: ropey::Rope, now: Instant) {
        self.schedule(req, now);
        self.snapshot = Some(rope);
    }
    pub fn flush_due(&mut self, now: Instant) -> bool {
        if self.pending.as_ref().is_some_and(|(due, _)| now >= *due) {
            self.dispatch();
            true
        } else {
            false
        }
    }
    pub fn request_immediate(&mut self, req: LineMapRequest) {
        self.schedule(req, Instant::now());
        self.dispatch();
    }
    fn dispatch(&mut self) {
        self.mailbox.lock().unwrap().request = self
            .pending
            .take()
            .map(|(_, req)| (req, self.snapshot.take()));
        // A full channel already has a wake queued for this mailbox.
        let _ = self.wake.as_ref().unwrap().try_send(());
    }
    pub fn poll(&mut self) -> Option<LineMap> {
        self.mailbox
            .lock()
            .unwrap()
            .result
            .take()
            .filter(|map| Some(&map.key) == self.latest.as_ref())
    }
}
impl Drop for LineMapService {
    fn drop(&mut self) {
        self.mailbox.lock().unwrap().request = None;
        self.wake.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
