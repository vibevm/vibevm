//! One serialized reporter, independent of walker and worker throughput.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use crate::{CopyProgress, CopyStats, LinkError, ProgressSink, TreeCoverage, TreeSummary};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Counters {
    stats: Mutex<CopyStats>,
    discovered: AtomicU64,
    written: AtomicU64,
}

impl Counters {
    pub(crate) fn discover(&self) {
        self.discovered.fetch_add(1, Ordering::Relaxed);
    }
    pub(crate) fn written(&self, n: u64) {
        self.written.fetch_add(n, Ordering::Relaxed);
    }
    pub(crate) fn commit(&self, stats: CopyStats) {
        self.stats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .merge(stats);
    }
    pub(crate) fn known(&self) -> CopyStats {
        *self.stats.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn snapshot(&self, finished: Option<TreeSummary>) -> CopyProgress {
        let stats = self.known();
        let complete = finished.is_some_and(|s| s.coverage == TreeCoverage::Complete);
        CopyProgress {
            files_done: stats.files,
            files_discovered: self.discovered.load(Ordering::Relaxed),
            logical_bytes_done: stats.bytes,
            copied_bytes_written: self.written.load(Ordering::Relaxed),
            reflinked_files: stats.reflinked_files,
            hardlinked_files: stats.hardlinked_files,
            copied_files: stats.copied_files,
            symlinks: stats.symlinked_entries,
            skipped: stats.skipped,
            cloned_trees: finished.map_or(0, |s| s.cloned_trees),
            files_total: complete.then_some(stats.files),
            bytes_total: complete.then_some(stats.bytes),
        }
    }
    pub(crate) fn observe(
        &self,
        sink: Option<&dyn ProgressSink>,
        work: impl FnOnce() -> Result<TreeSummary, LinkError>,
    ) -> Result<TreeSummary, LinkError> {
        let Some(sink) = sink else { return work() };
        std::thread::scope(|scope| {
            let (done, stop) = mpsc::channel::<()>();
            let reporter = scope.spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    stop.recv_timeout(Duration::from_millis(110))
                {
                    sink.update(self.snapshot(None));
                }
            });
            let result = work();
            drop(done);
            if let Err(panic) = reporter.join() {
                std::panic::resume_unwind(panic);
            }
            sink.update(self.snapshot(result.as_ref().ok().copied()));
            result
        })
    }
}
