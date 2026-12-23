#![deny(unsafe_code)]
use super::{now, private, store::*, sync_dir};
use std::{
    io::Write,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
enum Command {
    Save(u64, Changes, mpsc::Sender<Result<u64>>),
    Close(bool),
}
pub struct Writer {
    tx: mpsc::Sender<Command>,
    active: Arc<std::sync::atomic::AtomicBool>,
    join: Option<thread::JoinHandle<Result<()>>>,
    pub status: mpsc::Receiver<&'static str>,
}
use std::sync::atomic::Ordering::SeqCst;
impl Writer {
    pub fn start(mut profile: Profile) -> Self {
        let (tx, rx) = mpsc::channel();
        let (notify, status) = mpsc::channel();
        let active = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let busy = active.clone();
        let join = thread::spawn(move || {
            let mut due = 0;
            let mut uncertain = None;
            let mut halted = false;
            loop {
                match rx.recv_timeout(Duration::from_secs(60)) {
                    Ok(Command::Save(expected, changes, reply)) => {
                        let (done, wait) = mpsc::channel();
                        let notice = notify.clone();
                        let timer = thread::spawn(move || {
                            if matches!(
                                wait.recv_timeout(Duration::from_secs(30)),
                                Err(mpsc::RecvTimeoutError::Timeout)
                            ) {
                                let _ = notice.send("delayed");
                                let _ = wait.recv();
                                let _ = notice.send("ready");
                            }
                        });
                        let result = (|| {
                            if halted {
                                return Err(Error::Denied("profile-state-writer-closed"));
                            }
                            if let Some(prior) = uncertain {
                                let db = rusqlite::Connection::open_with_flags(
                                    profile.dir.join("profile.db"),
                                    rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
                                        | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
                                )?;
                                db.execute_batch("pragma synchronous=FULL;pragma foreign_keys=ON;pragma checkpoint_fullfsync=ON;")?;
                                profile.db = db;
                                let actual = profile.snapshot()?.revision;
                                if actual != prior {
                                    halted = true;
                                    let _ = notify.send("terminal-fault");
                                    return Err(Error::Conflict {
                                        expected: prior,
                                        actual,
                                    });
                                }
                                uncertain = None;
                            }
                            let r = profile.commit(expected, changes);
                            if matches!(r, Err(Error::Denied("profile-state-write-indeterminate")))
                            {
                                uncertain = Some(expected)
                            }
                            r
                        })();
                        let _ = done.send(());
                        let _ = timer.join();
                        busy.store(false, SeqCst);
                        let _ = reply.send(result);
                    }
                    Ok(Command::Close(compact)) => {
                        if compact {
                            profile.db.execute_batch(
                                "pragma incremental_vacuum;pragma wal_checkpoint(TRUNCATE);",
                            )?
                        }
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        profile.db.execute_batch("pragma shrink_memory")?
                    }
                }
                if !halted
                    && uncertain.is_none()
                    && now() >= due
                    && profile.snapshot()?.revision > 0
                {
                    due = profile.rotate(now()).unwrap_or_else(|_| now() + 60000);
                }
            }
            Ok(())
        });
        Self {
            tx,
            active,
            join: Some(join),
            status,
        }
    }
    pub fn dispatch(&self, revision: u64, changes: Changes) -> Result<mpsc::Receiver<Result<u64>>> {
        if self.join.as_ref().is_none_or(|j| j.is_finished()) {
            return Err(Error::Denied("profile-state-writer-closed"));
        }
        if self.active.swap(true, SeqCst) {
            return Err(Error::Denied("profile-state-writer-busy"));
        }
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Command::Save(revision, changes, tx))
            .map_err(|_| Error::Denied("profile-state-writer-closed"))?;
        Ok(rx)
    }
    pub fn drain(&mut self, compact: bool) -> Result<()> {
        if let Some(j) = self.join.take() {
            let _ = self.tx.send(Command::Close(compact));
            j.join()
                .map_err(|_| Error::Denied("profile-state-writer-exit"))??
        }
        Ok(())
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.drain(false);
    }
}
#[derive(Default, Clone)]
pub struct AtomicSnapshot(Arc<Mutex<(u64, bool)>>);
impl AtomicSnapshot {
    pub fn close(&self) {
        let mut s = self.0.lock().unwrap();
        s.0 += 1;
        s.1 = true;
    }
    pub fn schedule(
        &self,
        path: std::path::PathBuf,
        serialize: impl FnOnce() -> serde_json::Value + Send + 'static,
    ) -> Result<thread::JoinHandle<Result<bool>>> {
        let generation = {
            let mut s = self.0.lock().unwrap();
            if s.1 {
                return Err(Error::Denied("closed"));
            }
            s.0 += 1;
            s.0
        };
        let this = self.clone();
        Ok(thread::spawn(move || {
            this.publish(&path, generation, serialize())
        }))
    }
    pub fn finish(&self, path: &Path, value: serde_json::Value) -> Result<bool> {
        self.close();
        let generation = self.0.lock().unwrap().0;
        self.publish(path, generation, value)
    }
    fn publish(&self, path: &Path, generation: u64, value: serde_json::Value) -> Result<bool> {
        let dir = path.parent().ok_or(Error::Denied("missing directory"))?;
        private(dir)?;
        let bytes = serde_json::to_vec(&value)?;
        let state = self.0.lock().unwrap();
        if state.0 != generation || regular(path)? && std::fs::read(path)? == bytes {
            return Ok(false);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        sync_dir(dir)?;
        Ok(true)
    }
}
