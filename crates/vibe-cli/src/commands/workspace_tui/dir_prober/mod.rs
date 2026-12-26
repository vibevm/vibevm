#![deny(unsafe_code)]
//! Two shared workers. Dropping/replacing a pane generation cancels backpressure and Git.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
mod explorer;
mod phase_a;
mod phase_b;
mod worktree_inventory;
pub(crate) use worktree_inventory::WorktreeInventorySnapshot;
#[cfg(test)]
mod tests;
use super::tui_store::dir_meta_cache::{DirMeta, DirMetaCache};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::Duration,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ProbeOwner {
    Inventory = 0,
    FilesLeft = 1,
    FilesRight = 2,
    EmbeddedLeft = 3,
}
pub(crate) enum Listing {
    Worktrees(PathBuf),
    #[allow(
        dead_code,
        reason = "Directory requests are the VFS-04 Files receiver interface"
    )]
    Directory(PathBuf),
    Explorer(PathBuf, bool, bool),
}
#[derive(Default, Debug)]
pub(crate) struct FileEntryMeta {
    pub ignored: bool,
    pub size: u64,
    pub mtime_secs: u64,
    pub is_symlink: bool,
    pub symlink_target: Option<PathBuf>,
    pub broken_link: bool,
    pub readonly: bool,
    pub executable: bool,
    pub unix_mode: u32,
    pub nlink: u64,
}
impl FileEntryMeta {
    fn read(path: &PathBuf) -> Option<(PathBuf, Self)> {
        let m = path.symlink_metadata().ok()?;
        #[cfg(unix)]
        let (unix_mode, nlink) = {
            use std::os::unix::fs::MetadataExt;
            (m.mode(), m.nlink())
        };
        #[cfg(not(unix))]
        let (unix_mode, nlink) = (0, 1);
        let is_symlink = m.is_symlink();
        Some((
            path.clone(),
            Self {
                ignored: false,
                size: m.len(),
                mtime_secs: m
                    .modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                is_symlink,
                symlink_target: if is_symlink {
                    path.read_link().ok()
                } else {
                    None
                },
                broken_link: is_symlink && matches!(path.try_exists(), Ok(false)),
                readonly: m.permissions().readonly(),
                executable: unix_mode & 0o111 != 0,
                unix_mode,
                nlink,
            },
        ))
    }
}
pub(crate) enum Update {
    EntryMeta(Vec<(PathBuf, FileEntryMeta)>),
    Files(Vec<(PathBuf, bool)>, bool),
    WorktreeInventory(WorktreeInventorySnapshot),
    Error(String),
    Identity(Box<DirMeta>),
    Status(PathBuf, phase_b::Status),
}
struct Ticket {
    pane: ProbeOwner,
    generation: u64,
    sequence: u64,
    live: Arc<AtomicBool>,
}
struct Job {
    ticket: Ticket,
    listing: Listing,
}
struct Reply {
    pane: ProbeOwner,
    generation: u64,
    sequence: u64,
    update: Update,
}
pub(crate) struct AsyncDirProber {
    tx: SyncSender<Job>,
    rx: Receiver<Reply>,
    tokens: HashMap<ProbeOwner, (u64, u64, Arc<AtomicBool>)>,
    next: u64,
    pub(super) accepted: Vec<DirMeta>,
}
impl Drop for AsyncDirProber {
    fn drop(&mut self) {
        self.invalidate()
    }
}
impl Default for AsyncDirProber {
    fn default() -> Self {
        let (tx, rx) = mpsc::sync_channel::<Job>(64);
        let (out, replies) = mpsc::sync_channel(64);
        let jobs = Arc::new(Mutex::new(rx));
        for _ in 0..2 {
            let jobs = jobs.clone();
            let out = out.clone();
            thread::spawn(move || {
                loop {
                    let Ok(receiver) = jobs.lock() else { break };
                    let job = receiver.recv();
                    drop(receiver);
                    let Ok(job) = job else { break };
                    if job.ticket.live.load(Ordering::Acquire) {
                        work(job, &out)
                    }
                }
            });
        }
        Self {
            tx,
            rx: replies,
            tokens: Default::default(),
            next: 0,
            accepted: Vec::new(),
        }
    }
}
impl AsyncDirProber {
    pub fn invalidate(&mut self) {
        for (_, (_, _, token)) in self.tokens.drain() {
            token.store(false, Ordering::Release)
        }
    }
    pub fn submit(&mut self, pane: ProbeOwner, generation: u64, listing: Listing) -> bool {
        self.next += 1;
        let live = Arc::new(AtomicBool::new(true));
        let ticket = Ticket {
            pane,
            generation,
            sequence: self.next,
            live: live.clone(),
        };
        if self.tx.try_send(Job { ticket, listing }).is_err() {
            return false;
        }
        if let Some((_, _, old)) = self.tokens.insert(pane, (generation, self.next, live)) {
            old.store(false, Ordering::Release)
        }
        true
    }
    pub fn drain(
        &mut self,
        cache: &mut DirMetaCache,
        mut on: impl FnMut(ProbeOwner, Update),
    ) -> bool {
        self.accepted.clear();
        let mut changed = false;
        for reply in self.rx.try_iter().take(16) {
            if !self
                .tokens
                .get(&reply.pane)
                .is_some_and(|(g, seq, _)| *g == reply.generation && *seq == reply.sequence)
            {
                continue;
            }
            match reply.update {
                Update::Identity(mut meta) => {
                    if cache
                        .get(&meta.path)
                        .is_some_and(|row| row.snapshot > reply.sequence)
                    {
                        continue;
                    }
                    meta.snapshot = reply.sequence;
                    self.accepted.push((*meta).clone());
                    cache.insert(*meta);
                }
                Update::Status(path, (dirty, ab)) => {
                    let Some(mut row) = cache
                        .get(&path)
                        .filter(|row| row.snapshot == reply.sequence)
                        .cloned()
                    else {
                        continue;
                    };
                    row.dirty_summary = Some(dirty);
                    row.ahead_behind = ab;
                    self.accepted.push(row.clone());
                    cache.insert(row);
                }
                other => on(reply.pane, other),
            }
            changed = true
        }
        changed
    }
}
fn work(job: Job, out: &SyncSender<Reply>) {
    let t = job.ticket;
    let live = || t.live.load(Ordering::Acquire);
    let send = |update| {
        let mut msg = Reply {
            pane: t.pane,
            generation: t.generation,
            sequence: t.sequence,
            update,
        };
        while live() {
            match out.try_send(msg) {
                Ok(()) => return true,
                Err(TrySendError::Full(m)) => msg = m,
                Err(_) => return false,
            }
            thread::sleep(Duration::from_millis(5))
        }
        false
    };
    let mut snapshot = phase_a::Snapshot::default();
    let (hide, follow) = match &job.listing {
        Listing::Explorer(_, h, f) => (*h, *f),
        _ => (false, false),
    };
    let listing: anyhow::Result<Vec<PathBuf>> = (|| match job.listing {
        Listing::Worktrees(root) => {
            let inventory = WorktreeInventorySnapshot::load(&root, &mut snapshot)?;
            let paths = inventory.rows.iter().map(|row| row.path.clone()).collect();
            send(Update::WorktreeInventory(inventory));
            Ok(paths)
        }
        Listing::Directory(root) | Listing::Explorer(root, _, _) => {
            let mut rows = Vec::new();
            let mut iter = std::fs::read_dir(&root)?;
            for e in iter.by_ref().take(4096) {
                if !live() {
                    return Ok(vec![]);
                }
                let e = e?;
                rows.push((e.path(), e.file_type()?.is_dir()));
            }
            let ignored = explorer::filter(&root, &mut rows, hide, follow, live);
            let paths = std::iter::once(root)
                .chain(rows.iter().filter(|(_, dir)| *dir).map(|(p, _)| p.clone()))
                .collect();
            send(Update::Files(rows.clone(), iter.next().is_some()));
            for batch in rows.chunks(128) {
                let meta = batch
                    .iter()
                    .take_while(|_| live())
                    .filter_map(|(p, _)| FileEntryMeta::read(p))
                    .map(|(p, mut m)| {
                        m.ignored = ignored.contains(&p);
                        (p, m)
                    })
                    .collect();
                if !send(Update::EntryMeta(meta)) {
                    break;
                }
            }
            Ok(paths)
        }
    })();
    let paths = match listing {
        Ok(list) => list,
        Err(e) => {
            send(Update::Error(e.to_string()));
            return;
        }
    };
    let mut git = Vec::new();
    for path in paths {
        if !live() {
            return;
        }
        let meta = snapshot.probe(&path);
        if meta.git_common_dir.is_some() {
            git.push(path)
        }
        if !send(Update::Identity(Box::new(meta))) {
            return;
        }
    }
    for path in git {
        if !live() {
            return;
        }
        if let Some(status) = phase_b::status(&path, live)
            && !send(Update::Status(path, status))
        {
            return;
        }
    }
}
