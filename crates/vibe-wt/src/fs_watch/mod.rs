//! In-process snapshot backend. Each stream has a private bounded mailbox.
#![deny(unsafe_code)]
mod health;
use glob::Pattern;
pub use health::*;
use std::{
    collections::{BTreeMap, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Tree,
    File,
}
#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub remote: bool,
    pub ignore: Vec<PathBuf>,
    pub exclude: Vec<Pattern>,
    pub include: Vec<Pattern>,
    pub batch: usize,
    pub probe: Option<PathBuf>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Tree,
            remote: false,
            ignore: vec![],
            exclude: vec![],
            include: vec![],
            batch: 5000,
            probe: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    pub directory: bool,
    pub removed: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Started,
    Subscribed,
    Failed(io::ErrorKind),
    Unsupported(Option<Vec<u8>>),
    Files(Vec<Change>),
    ResyncRequired,
    Delivery(Health),
    PlannedRestart,
    WatchError(io::ErrorKind),
    Unsubscribed,
    Cancelled,
    Shutdown,
}
#[derive(Default)]
struct Queue {
    control: VecDeque<Event>,
    files: VecDeque<Event>,
    overflow: bool,
    health: Health,
    terminal: Option<Event>,
    closed: bool,
}
impl Queue {
    fn control(&mut self, event: Event) {
        if self.control.len() >= 4096 {
            self.resync()
        } else {
            self.control.push_back(event)
        }
    }
    fn resync(&mut self) {
        if !self.overflow {
            self.files.clear();
            self.overflow = true;
            self.control.push_front(Event::Delivery(Health::Stalled))
        }
    }
    fn health(&mut self, h: Health) {
        if self.health != h {
            self.health = h;
            if !self.overflow {
                self.control(Event::Delivery(h))
            }
        }
    }
    fn send(&mut self, changes: Vec<Change>) {
        if self.overflow || self.terminal.is_some() {
            return;
        }
        if self.files.len() >= 32 {
            self.resync()
        } else {
            self.files.push_back(Event::Files(changes))
        }
    }
    fn pop(&mut self) -> Option<Event> {
        if let Some(e) = self.control.pop_front() {
            return Some(e);
        }
        if self.overflow {
            self.overflow = false;
            self.control(Event::Delivery(self.health));
            return Some(Event::ResyncRequired);
        }
        self.files.pop_front().or_else(|| self.terminal.take())
    }
}
#[derive(Default)]
struct Mail {
    reconnect: std::sync::atomic::AtomicBool,
    queue: Mutex<Queue>,
    wake: Condvar,
}
impl Mail {
    fn update(&self, f: impl FnOnce(&mut Queue)) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if !q.closed {
            f(&mut q);
            self.wake.notify_all()
        }
    }
    fn close(&self, event: Event) {
        self.update(|q| {
            *q = Queue {
                closed: true,
                terminal: Some(event),
                ..Queue::default()
            }
        })
    }
}
pub struct Subscription {
    pub id: String,
    pub generation: u64,
    mail: Arc<Mail>,
}
impl Subscription {
    pub fn recv_timeout(&self, timeout: Duration) -> Option<Event> {
        let q = self.mail.queue.lock().ok()?;
        let (mut q, _) = self
            .mail
            .wake
            .wait_timeout_while(q, timeout, |q| {
                !q.closed
                    && q.terminal.is_none()
                    && q.files.is_empty()
                    && !q.overflow
                    && q.control.is_empty()
            })
            .ok()?;
        q.pop()
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        self.mail.close(Event::Shutdown)
    }
}
struct Running {
    mail: Arc<Mail>,
    handle: thread::JoinHandle<()>,
    client: String,
}
impl Running {
    fn stop(self, event: Event) {
        self.mail.close(event);
        let _ = self.handle.join();
    }
}
#[derive(Default)]
pub struct Watcher {
    active: BTreeMap<String, Running>,
    generation: u64,
}
impl Watcher {
    pub fn subscribe(
        &mut self,
        id: &str,
        client: &str,
        path: &Path,
        options: Options,
    ) -> Subscription {
        self.unsubscribe(id);
        self.active.retain(|_, r| !r.handle.is_finished());
        self.generation += 1;
        let mail = Arc::new(Mail::default());
        let sub = Subscription {
            id: id.into(),
            generation: self.generation,
            mail: mail.clone(),
        };
        mail.update(|q| q.control(Event::Started));
        let start = || -> io::Result<Option<Running>> {
            if !(1..=200).contains(&id.chars().count()) || !(1..=5000).contains(&options.batch) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            if options.remote && options.mode == Mode::File
                || path.to_string_lossy().starts_with(r"\\")
                || path.starts_with("/Volumes")
            {
                mail.update(|q| {
                    q.health(Health::Paused);
                    q.terminal = Some(Event::Unsupported(if options.mode == Mode::File {
                        path.is_file().then(|| fs::read(path).ok()).flatten()
                    } else {
                        None
                    }));
                    q.closed = true
                });
                return Ok(None);
            }
            let spelling = path.to_owned();
            let root = path.canonicalize()?;
            if !(match options.mode {
                Mode::Tree => root.is_dir(),
                Mode::File => root.is_file(),
            }) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let initial = match scan(&root, &options) {
                Ok(snapshot) => Some(snapshot),
                Err(e) if e.raw_os_error() == Some(28) => None,
                Err(e) => return Err(e),
            };
            let channel = mail.clone();
            let handle = thread::Builder::new().spawn(move || {
                channel.update(|q| q.control(Event::Subscribed));
                run(&channel, &root, &spelling, options, initial)
            })?;
            Ok(Some(Running {
                mail: mail.clone(),
                handle,
                client: client.into(),
            }))
        };
        match start() {
            Ok(Some(r)) => {
                self.active.insert(id.into(), r);
            }
            Ok(None) => {}
            Err(e) => mail.update(|q| {
                q.terminal = Some(Event::Failed(e.kind()));
                q.closed = true
            }),
        }
        sub
    }
    pub fn unsubscribe(&mut self, id: &str) -> bool {
        if let Some(r) = self.active.remove(id) {
            r.stop(Event::Unsubscribed);
            true
        } else {
            false
        }
    }
    pub fn cancel(&mut self, id: &str) -> bool {
        if let Some(r) = self.active.remove(id) {
            r.stop(Event::Cancelled);
            true
        } else {
            false
        }
    }
    pub fn disconnect(&mut self, client: &str) {
        let ids: Vec<_> = self
            .active
            .iter()
            .filter(|(_, r)| r.client == client)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            self.unsubscribe(&id);
        }
    }
    pub fn reconnect(&self, id: &str) {
        if let Some(r) = self.active.get(id) {
            r.mail
                .reconnect
                .store(true, std::sync::atomic::Ordering::Release)
        }
    }
    pub fn overflow(&self, id: &str) {
        if let Some(r) = self.active.get(id) {
            r.mail.update(Queue::resync)
        }
    }
    pub fn shutdown(&mut self) {
        for (_, r) in std::mem::take(&mut self.active) {
            r.stop(Event::Shutdown)
        }
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        self.shutdown()
    }
}
type Snapshot = BTreeMap<PathBuf, (bool, u64, SystemTime)>;
fn scan(root: &Path, opt: &Options) -> io::Result<Snapshot> {
    let mut out = Snapshot::new();
    if opt.mode == Mode::File && !root.try_exists()? {
        return Ok(out);
    }
    let entries = walkdir::WalkDir::new(root)
        .follow_root_links(false)
        .max_depth(if opt.mode == Mode::File {
            0
        } else {
            usize::MAX
        })
        .into_iter()
        .filter_entry(|e| {
            let rel = e.path().strip_prefix(root).unwrap_or(e.path());
            e.depth() == 0
                || (!e.file_name().eq_ignore_ascii_case(".git")
                    && !opt.ignore.iter().any(|i| rel.starts_with(i))
                    && !opt.exclude.iter().any(|p| p.matches_path(rel)))
        });
    for e in entries {
        let e = e?;
        if opt.probe.is_some() && e.file_name().to_string_lossy().starts_with(".vwt-probe-") {
            continue;
        }
        if e.depth() == 0 && opt.mode == Mode::Tree {
            if !e.file_type().is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            continue;
        }
        let rel = e.path().strip_prefix(root).map_err(io::Error::other)?;
        if !opt.include.is_empty() && !opt.include.iter().any(|p| p.matches_path(rel)) {
            continue;
        }
        let m = e.metadata()?;
        out.insert(
            rel.into(),
            (
                m.is_dir(),
                if m.is_dir() { 0 } else { m.len() },
                if m.is_dir() {
                    SystemTime::UNIX_EPOCH
                } else {
                    m.modified()?
                },
            ),
        );
    }
    Ok(out)
}
fn run(mail: &Mail, root: &Path, alias: &Path, opt: Options, initial: Option<Snapshot>) {
    let mut canary = Canary::default();
    let mut probe: Option<tempfile::NamedTempFile> = None;
    let mut retry = Retry::default();
    let mut waiting = initial.is_none();
    let mut previous = initial.unwrap_or_default();
    if waiting {
        retry.limited(Instant::now());
        mail.update(|q| q.health(Health::Paused));
    }
    loop {
        let Ok(q) = mail.queue.lock() else { return };
        let Ok((q, _)) = mail
            .wake
            .wait_timeout_while(q, Duration::from_millis(50), |q| !q.closed)
        else {
            return;
        };
        if q.closed {
            return;
        }
        drop(q);
        let now = Instant::now();
        if mail
            .reconnect
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            retry.reconnect(now)
        }
        if waiting && !retry.due(now) {
            continue;
        }
        let current = match scan(root, &opt) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound && root.exists() => continue,
            Err(e) if e.raw_os_error() == Some(28) => {
                waiting = true;
                retry.limited(now);
                mail.update(|q| q.health(Health::Paused));
                continue;
            }
            Err(e) => {
                mail.update(|q| {
                    q.health(Health::Paused);
                    q.terminal = Some(Event::WatchError(e.kind()));
                    q.closed = true
                });
                return;
            }
        };
        if retry.recovered() {
            waiting = false;
            mail.update(|q| {
                q.health(Health::Unknown);
                q.resync()
            })
        }
        let mut changes = Vec::new();
        for (p, m) in current
            .iter()
            .filter(|(p, m)| previous.get(*p) != Some(*m))
            .chain(previous.iter().filter(|(p, _)| !current.contains_key(*p)))
        {
            changes.push(Change {
                path: if p.as_os_str().is_empty() {
                    alias.into()
                } else {
                    alias.join(p)
                },
                directory: m.0,
                removed: !current.contains_key(p),
            })
        }
        previous = current;
        if let Some(dir) = &opt.probe {
            if !changes.is_empty()
                || probe.as_ref().is_some_and(|p| {
                    fs::read_dir(dir).is_ok_and(|mut entries| {
                        entries.any(|entry| entry.is_ok_and(|e| e.path() == p.path()))
                    })
                })
            {
                probe = None;
                canary.delivered(now)
            }
            match canary.tick(now, true) {
                Action::Wait => {}
                Action::Reset => {
                    previous.clear();
                    mail.update(|q| {
                        q.control(Event::PlannedRestart);
                        q.resync()
                    })
                }
                Action::Probe => match tempfile::Builder::new()
                    .prefix(".vwt-probe-")
                    .tempfile_in(dir)
                    .and_then(|p| {
                        fs::write(p.path(), b"probe")?;
                        Ok(p)
                    }) {
                    Ok(p) => probe = Some(p),
                    Err(_) => canary.failed(),
                },
            }
            mail.update(|q| q.health(canary.health()))
        }
        if !changes.is_empty() {
            mail.update(|q| {
                for batch in changes.chunks(opt.batch) {
                    q.send(batch.to_vec());
                    if q.overflow {
                        break;
                    }
                }
            })
        }
    }
}
