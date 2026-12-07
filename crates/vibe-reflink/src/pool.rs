//! Bounded queue for jobs already admitted by the single walker. Workers never
//! create parents, unlink existing entries, or decide linking policy.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use crate::copy_job::copy_file;
use crate::platform::with_background_io;
use crate::progress::Counters;
use crate::{LinkError, LinkOptions, TreeRun};
use std::path::{Path, PathBuf};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::{io, thread};

struct Job {
    src: PathBuf,
    dst: PathBuf,
}

struct Workers<'a> {
    queue: Mutex<mpsc::Receiver<Job>>,
    cancelled: AtomicBool,
    first_error: Mutex<Option<LinkError>>,
    counters: &'a Counters,
    opts: LinkOptions,
    observed: bool,
}

impl Workers<'_> {
    fn consume(&self) {
        loop {
            let job = self.queue.lock().unwrap_or_else(|e| e.into_inner()).recv();
            let Ok(job) = job else { break };
            if self.cancelled.load(Ordering::Acquire) {
                continue;
            }
            match copy_file(
                &job.src,
                &job.dst,
                self.opts,
                self.observed.then_some(self.counters),
            ) {
                Ok(stats) => self.counters.commit(stats),
                Err(err) => {
                    self.first_error
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get_or_insert(err);
                    self.cancelled.store(true, Ordering::Release);
                }
            }
        }
    }
}

pub(crate) type Submit<'a> = dyn FnMut(&Path, &Path) -> Result<(), LinkError> + 'a;

pub(crate) fn with_copy_pool<T>(
    run: &TreeRun<'_>,
    opts: LinkOptions,
    counters: &Counters,
    produce: impl FnOnce(&mut Submit<'_>, &AtomicBool) -> Result<T, LinkError>,
) -> Result<T, LinkError> {
    let n = run.concurrency.get().min(64);
    let (tx, rx) = mpsc::sync_channel(2 * n);
    let workers = Workers {
        queue: Mutex::new(rx),
        cancelled: AtomicBool::new(false),
        first_error: Mutex::new(None),
        counters,
        opts,
        observed: run.progress.is_some(),
    };
    let result = thread::scope(|scope| {
        let mut started = 0;
        let mut submit = |src: &Path, dst: &Path| {
            if started < n {
                thread::Builder::new()
                    .name("vibe-copy".to_owned())
                    .spawn_scoped(scope, || {
                        with_background_io(run.background_io, || workers.consume())
                    })
                    .map_err(|e| LinkError::io(dst, e))?;
                started += 1;
            }
            tx.send(Job {
                src: src.to_owned(),
                dst: dst.to_owned(),
            })
            .map_err(|_| LinkError::io(dst, io::Error::other("copy worker unavailable")))
        };
        let result = produce(&mut submit, &workers.cancelled);
        if result.is_err() {
            workers.cancelled.store(true, Ordering::Release);
        }
        drop(tx);
        result
    });
    let first = workers
        .first_error
        .into_inner()
        .unwrap_or_else(|e| e.into_inner());
    match first {
        Some(err) => Err(err),
        None => result,
    }
}
