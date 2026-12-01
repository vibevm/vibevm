//! Reusable runtime and a synchronous boundary safe in either Tokio runtime flavor.
use super::SpotTorrentError;
use crate::spot::progress::{self, Phase};
use std::{
    future::Future,
    sync::{Arc, mpsc},
};
use tokio::runtime::{Builder, Runtime};

pub(crate) struct SyncRuntime(Option<Runtime>);
impl SyncRuntime {
    pub(crate) fn new() -> Result<Arc<Self>, SpotTorrentError> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        Ok(Arc::new(Self(Some(runtime))))
    }
    pub(crate) fn run<T, F, B>(&self, build: B) -> Result<T, SpotTorrentError>
    where
        T: Send,
        F: Future<Output = Result<T, SpotTorrentError>>,
        B: FnOnce(mpsc::Sender<Phase>) -> F + Send,
    {
        let runtime = self
            .0
            .as_ref()
            .ok_or_else(|| SpotTorrentError::Engine("runtime stopped".into()))?;
        // Always use a helper: block_in_place is unavailable in current-thread runtimes.
        // Forward events to the caller's thread-local request reporter.
        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            let task = scope.spawn(move || runtime.block_on(build(tx)));
            for event in rx {
                progress::emit(event);
            }
            task.join()
                .map_err(|_| SpotTorrentError::Engine("torrent operation failed".into()))?
        })
    }
}
impl Drop for SyncRuntime {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}
