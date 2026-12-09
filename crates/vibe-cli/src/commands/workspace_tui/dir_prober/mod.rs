//! Two shared workers. Dropping/replacing a pane generation cancels backpressure and Git.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
mod phase_a;
mod phase_b;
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
pub(crate) type PaneId = u8;
pub(crate) enum Listing {
    Worktrees(PathBuf),
    #[allow(
        dead_code,
        reason = "Directory requests are the VFS-04 Files receiver interface"
    )]
    Directory(PathBuf),
}
pub(crate) enum Update {
    Files(Vec<(PathBuf, bool)>, bool),
    Listing {
        common: Option<PathBuf>,
        paths: Vec<PathBuf>,
    },
    Error(String),
    Identity(Box<DirMeta>),
    Status(PathBuf, phase_b::Status),
}
struct Ticket {
    pane: PaneId,
    generation: u64,
    sequence: u64,
    live: Arc<AtomicBool>,
}
struct Job {
    ticket: Ticket,
    listing: Listing,
}
struct Reply {
    pane: PaneId,
    generation: u64,
    sequence: u64,
    update: Update,
}
pub(crate) struct AsyncDirProber {
    tx: SyncSender<Job>,
    rx: Receiver<Reply>,
    tokens: HashMap<PaneId, (u64, u64, Arc<AtomicBool>)>,
    next: u64,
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
        }
    }
}
impl AsyncDirProber {
    pub fn invalidate(&mut self) {
        for (_, (_, _, token)) in self.tokens.drain() {
            token.store(false, Ordering::Release)
        }
    }
    pub fn submit(&mut self, pane: PaneId, generation: u64, listing: Listing) -> bool {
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
    pub fn drain(&mut self, cache: &mut DirMetaCache, mut on: impl FnMut(PaneId, Update)) -> bool {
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
    let listing: anyhow::Result<_> = (|| match job.listing {
        Listing::Worktrees(root) => {
            let repo = vibe_wt::RepoContext::discover(&root)?;
            let paths = repo
                .list_worktrees()?
                .into_iter()
                .filter(|w| !w.is_bare && !w.is_prunable)
                .map(|w| w.path)
                .collect::<Vec<_>>();
            Ok((Some(repo.git_common_dir), paths))
        }
        Listing::Directory(root) => {
            let mut rows = Vec::new();
            let mut iter = std::fs::read_dir(&root)?;
            for e in iter.by_ref().take(4096) {
                let e = e?;
                rows.push((e.path(), e.file_type()?.is_dir()));
            }
            let paths = std::iter::once(root)
                .chain(rows.iter().filter(|(_, dir)| *dir).map(|(p, _)| p.clone()))
                .collect();
            send(Update::Files(rows, iter.next().is_some()));
            Ok((None, paths))
        }
    })();
    let (common, paths) = match listing {
        Ok(list) => list,
        Err(e) => {
            send(Update::Error(e.to_string()));
            return;
        }
    };
    if common.is_some()
        && !send(Update::Listing {
            common,
            paths: paths.clone(),
        })
    {
        return;
    }
    let mut snapshot = phase_a::Snapshot::default();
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
