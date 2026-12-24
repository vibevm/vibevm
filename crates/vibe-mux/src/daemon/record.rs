#![deny(unsafe_code)]
use super::history::{Frame, Log, restore};
use crate::term::Terminal;
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    thread::{self, JoinHandle},
};
fn apply(term: &mut Terminal, frame: &Frame) {
    match frame {
        Frame::Output(b) => term.replay(b),
        Frame::Resize(c, r) => term.resize((*c).into(), (*r).into(), false),
        Frame::Clear => term.replay(b"\x1b[3J\x1b[2J\x1b[H"),
        Frame::Checkpoint(_) => (),
    }
}
pub fn recover(dir: &Path, limit: usize) -> io::Result<Terminal> {
    let (seed, replay) = restore(dir)?;
    let mut term = Terminal::new(80, 24, limit);
    if !seed.is_empty() {
        let (cols, rows, body): (usize, usize, String) = serde_json::from_slice(&seed)?;
        term.resize(cols, rows, false);
        term.replay(body.as_bytes())
    }
    for f in replay.frames {
        apply(&mut term, &f)
    }
    Ok(term)
}
#[derive(Clone)]
pub struct Sink {
    tx: SyncSender<Frame>,
    failed: Arc<AtomicBool>,
}
impl Sink {
    pub fn submit(&self, f: Frame) {
        if !self.failed() && self.tx.try_send(f).is_err() {
            self.failed.store(true, Ordering::Release)
        }
    }
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}
/// Disk latency never blocks a query reply. Overflow freezes the valid prefix rather than recording a gap.
pub fn start(
    dir: &Path,
    cols: u16,
    rows: u16,
    limit: usize,
) -> io::Result<(Sink, JoinHandle<io::Result<()>>)> {
    let mut log = Log::create(dir)?;
    log.append(Frame::Resize(cols, rows), Vec::new)?;
    let (tx, rx) = sync_channel(256);
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();
    let join = thread::Builder::new().spawn(move || {
        let mut term = Terminal::new(cols.into(), rows.into(), limit);
        for f in rx {
            let snapshot = || {
                let g = term.grid();
                serde_json::to_vec(&(g.cols, g.rows.len(), g.clean_copy().replace('\n', "\r\n")))
                    .unwrap_or_default()
            };
            let copy = match &f {
                Frame::Output(b) => Frame::Output(b.clone()),
                Frame::Resize(c, r) => Frame::Resize(*c, *r),
                Frame::Clear => Frame::Clear,
                Frame::Checkpoint(_) => return Err(io::ErrorKind::InvalidInput.into()),
            };
            if let Err(e) = log.append(copy, snapshot) {
                flag.store(true, Ordering::Release);
                return Err(e);
            }
            apply(&mut term, &f)
        }
        log.sync()
    })?;
    Ok((Sink { tx, failed }, join))
}
#[cfg(all(test, unix))]
#[test]
fn cold() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("record");
    let (sink, join) = start(&dir, 80, 24, 5000).unwrap();
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.env_clear().args(["-c", "printf restored"]);
    let mut p = super::unix::Pty::recorded(cmd, 80, 24, 5000, Some(sink)).unwrap();
    p.wait().unwrap();
    drop(p);
    join.join().unwrap().unwrap();
    assert_eq!(recover(&dir, 5000).unwrap().grid().clean_copy(), "restored")
}
