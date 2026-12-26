#![deny(unsafe_code)]
use crate::{error::WtResult, lifetime};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
#[derive(Clone, Debug)]
pub struct Tree {
    pub name: String,
    pub path: PathBuf,
    pub reclaimable: bool,
}
#[derive(Clone, Debug)]
pub struct Repository {
    pub name: String,
    pub trees: Vec<Tree>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Row {
    pub repo: String,
    pub name: String,
    pub bytes: u64,
    pub reclaimable: u64,
}
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub total: u64,
    pub reclaimable: u64,
    pub unavailable: usize,
    pub errors: Vec<(String, String)>,
}
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub id: String,
    pub complete: bool,
    pub started: u128,
    pub updated: u128,
    pub repos: usize,
    pub scanned_repos: usize,
    pub trees: usize,
    pub scanned_trees: usize,
    pub repo: String,
    pub tree: String,
}
#[derive(Debug)]
pub enum Error {
    Cancelled,
    Timeout,
    Store(crate::error::WtError),
    Worker,
}
#[derive(Default, Clone)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release)
    }
    fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}
pub fn reopen(common: &Path) -> WtResult<Option<Snapshot>> {
    Ok(lifetime::read_store(common, "disk-scan")?.pop())
}
fn measure(root: PathBuf, stop: Cancel) -> io::Result<u64> {
    let mut dirs = vec![root];
    let mut bytes = 0u64;
    while let Some(dir) = dirs.pop() {
        if !dir.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("not a directory"));
        }
        for entry in fs::read_dir(dir)? {
            if stop.stopped() {
                return Err(io::Error::other("cancelled"));
            }
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_dir() {
                dirs.push(entry.path())
            } else if meta.is_file() {
                bytes = bytes.saturating_add(meta.len())
            }
        }
    }
    Ok(bytes)
}
fn now() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
/// A coordinator separate from the filesystem worker can report timeout even during a blocked read.
pub fn start(
    common: PathBuf,
    id: String,
    repos: Vec<Repository>,
    stop: Cancel,
    progress: mpsc::Sender<Progress>,
) -> thread::JoinHandle<Result<Snapshot, Error>> {
    thread::spawn(move || {
        let start = Instant::now();
        let check = || {
            if stop.stopped() {
                return Err(Error::Cancelled);
            }
            if start.elapsed() >= Duration::from_secs(120) {
                stop.cancel();
                return Err(Error::Timeout);
            }
            Ok(())
        };
        check()?;
        let mut p = Progress {
            id,
            started: now(),
            repos: repos.len(),
            trees: repos.iter().map(|r| r.trees.len()).sum(),
            ..Default::default()
        };
        let emit = |p: &mut Progress| {
            p.updated = now();
            let _ = progress.send(p.clone());
        };
        emit(&mut p);
        let mut out = Snapshot::default();
        for repo in repos {
            check()?;
            p.repo = repo.name.clone();
            if repo.trees.is_empty() {
                out.unavailable += 1;
                out.errors
                    .push((repo.name.clone(), "no accessible checkout".into()));
            }
            for tree in repo.trees {
                check()?;
                p.tree = tree.name.clone();
                emit(&mut p);
                let (tx, rx) = mpsc::channel();
                let cancel = stop.clone();
                thread::spawn(move || {
                    let _ = tx.send(measure(tree.path, cancel));
                });
                let measured = loop {
                    check()?;
                    match rx.recv_timeout(Duration::from_millis(20)) {
                        Ok(result) => break result,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Error::Worker),
                        Err(_) => (),
                    }
                };
                match measured {
                    Ok(bytes) => {
                        let reclaimable = if tree.reclaimable { bytes } else { 0 };
                        out.total = out.total.saturating_add(bytes);
                        out.reclaimable = out.reclaimable.saturating_add(reclaimable);
                        out.rows.push(Row {
                            repo: repo.name.clone(),
                            name: tree.name,
                            bytes,
                            reclaimable,
                        });
                    }
                    Err(e) => {
                        out.unavailable += 1;
                        out.errors
                            .push((repo.name.clone(), format!("{}: {e}", tree.name)));
                    }
                }
                p.scanned_trees += 1;
                emit(&mut p);
            }
            p.scanned_repos += 1;
            p.tree.clear();
            emit(&mut p);
        }
        out.rows
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.name.cmp(&b.name)));
        check()?;
        lifetime::update_store(&common, "disk-scan", |rows| {
            if let Err(e) = check() {
                return (Err(e), false);
            }
            rows.clear();
            rows.push(out.clone());
            (Ok(()), true)
        })
        .map_err(Error::Store)??;
        p.complete = true;
        emit(&mut p);
        Ok(out)
    })
}
#[derive(Debug, Clone)]
pub struct Tile {
    pub name: String,
    pub bytes: u64,
    pub omitted: usize,
}
impl Tile {
    pub fn synthetic(&self) -> bool {
        self.omitted > 0
    }
}
pub fn compact(mut tiles: Vec<Tile>) -> Vec<Tile> {
    tiles.retain(|t| !t.synthetic());
    tiles.sort_by_key(|t| std::cmp::Reverse(t.bytes));
    if tiles.len() > 47 {
        let rest = tiles.split_off(47);
        tiles.push(Tile {
            name: "Other".into(),
            bytes: rest.iter().fold(0u64, |n, t| n.saturating_add(t.bytes)),
            omitted: rest.len(),
        });
    }
    tiles
}
