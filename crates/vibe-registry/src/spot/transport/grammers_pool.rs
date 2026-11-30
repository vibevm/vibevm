//! Session leases keyed by a digest. A failed write is never blindly replayed.
use super::*;
use crate::spot::{accounts::AccountManager, transport::PeerCacheStorage};
use sha2::{Digest, Sha256};
fn fingerprint(s: &SessionToken) -> [u8; 32] {
    Sha256::digest(s.0.as_bytes()).into()
}
fn storage_error() -> TelegramError {
    TelegramError::Internal("private peer cache unavailable".into())
}
pub(super) struct PooledLiveSession {
    client: Client,
    store: Arc<GrammersSessionStore>,
    runner: JoinHandle<()>,
    account: Option<String>,
    last: Mutex<Option<[u8; 32]>>,
}
impl Drop for PooledLiveSession {
    fn drop(&mut self) {
        self.runner.abort();
    }
}
impl GrammersTransport {
    pub fn with_peer_cache(mut self, cache: Arc<dyn PeerCacheStorage>) -> Self {
        self.cache = Some(cache);
        self
    }
    pub fn with_persistent_cache(self, settings: &std::path::Path) -> Self {
        self.with_peer_cache(Arc::new(AccountManager::from_settings_dir(settings)))
    }
    pub(super) fn bind(&self, s: &SessionToken, id: &str) -> Result<(), TelegramError> {
        let key = fingerprint(s);
        let previous = self
            .bindings
            .lock()
            .map_err(|_| storage_error())?
            .insert(key, id.to_owned());
        if previous.as_deref() != Some(id) {
            self.evict_session(s);
        }
        Ok(())
    }
    fn acquire(&self, s: &SessionToken) -> Result<Arc<PooledLiveSession>, TelegramError> {
        let key = fingerprint(s);
        let mut map = self.sessions.lock().map_err(|_| storage_error())?;
        if let Some(p) = map.get(&key) {
            return Ok(p.clone());
        }
        let account = self
            .bindings
            .lock()
            .map_err(|_| storage_error())?
            .get(&key)
            .cloned();
        let store = Arc::new(GrammersSessionStore::from_token(s)?);
        if let (Some(cache), Some(id)) = (&self.cache, &account) {
            store.hydrate(cache.load(id).map_err(|_| storage_error())?)?;
        }
        let p = self.runtime.block_on(async {
            // Surface rejections to the bounded, observable per-operation retry handler.
            // In particular, never replay a write merely because its response was lost.
            let pool = SenderPool::with_configuration(
                store.clone(),
                self.api.api_id,
                grammers_mtsender::ConnectionParams {
                    retry_policy: Box::new(grammers_mtsender::NoRetries),
                    ..Default::default()
                },
            );
            let client = Client::new(pool.handle);
            let runner = tokio::spawn(async move {
                let _ = pool.runner.run().await;
            });
            Arc::new(PooledLiveSession {
                client,
                store,
                runner,
                account,
                last: Mutex::new(None),
            })
        });
        map.insert(key, p.clone());
        Ok(p)
    }
    fn flush(&self, p: &PooledLiveSession) -> Result<(), TelegramError> {
        if let (Some(cache), Some(id)) = (&self.cache, &p.account) {
            let mut last = p.last.lock().map_err(|_| storage_error())?;
            let snap = p.store.snapshot_cache()?;
            let digest: [u8; 32] =
                Sha256::digest(serde_json::to_vec(&snap).map_err(|_| storage_error())?).into();
            if last.as_ref() != Some(&digest) {
                cache.save(id, &snap).map_err(|_| storage_error())?;
                *last = Some(digest);
            }
        }
        Ok(())
    }
    fn run_once<T>(
        &self,
        s: &SessionToken,
        f: impl AsyncFnOnce(Client, Arc<GrammersSessionStore>) -> Result<T, TelegramError>,
    ) -> Result<T, TelegramError> {
        let p = self.acquire(s)?;
        let result = self.runtime.block_on(f(p.client.clone(), p.store.clone()));
        let flushed = self.flush(&p);
        if matches!(result, Err(TelegramError::Disconnected)) {
            let mut map = self.sessions.lock().map_err(|_| storage_error())?;
            let k = fingerprint(s);
            if map.get(&k).is_some_and(|x| Arc::ptr_eq(x, &p)) {
                map.remove(&k);
            }
        }
        match result {
            Ok(value) => {
                flushed?;
                Ok(value)
            }
            Err(e) => Err(e),
        }
    }
    pub(super) fn with_session<T>(
        &self,
        s: &SessionToken,
        f: impl AsyncFnOnce(Client, Arc<GrammersSessionStore>) -> Result<T, TelegramError>,
    ) -> Result<T, TelegramError> {
        self.run_once(s, f)
    }
    pub(super) fn with_read_session<T>(
        &self,
        s: &SessionToken,
        f: impl AsyncFn(Client, Arc<GrammersSessionStore>) -> Result<T, TelegramError>,
    ) -> Result<T, TelegramError> {
        match self.run_once(s, &f) {
            Err(TelegramError::Disconnected) => self.run_once(s, f),
            r => r,
        }
    }
    pub fn active_session_count(&self) -> usize {
        self.sessions.lock().map_or(0, |m| m.len())
    }
    pub fn evict_session(&self, s: &SessionToken) {
        if let Ok(mut m) = self.sessions.lock()
            && let Some(p) = m.remove(&fingerprint(s))
        {
            let _ = self.flush(&p);
            p.runner.abort();
        }
    }
    pub fn shutdown(&self) {
        if let Ok(mut m) = self.sessions.lock() {
            for (_, p) in m.drain() {
                let _ = self.flush(&p);
                p.runner.abort();
            }
        }
        if let Ok(mut m) = self.bindings.lock() {
            m.clear();
        }
    }
}
impl Drop for GrammersTransport {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU8, Ordering};
    #[test]
    fn local_leases_reuse_evict_and_retry_reads_only() {
        let t = GrammersTransport::new(GrammersApiConfig::default()).unwrap();
        let s = GrammersSessionStore::default().to_token().unwrap();
        let a = t.acquire(&s).unwrap();
        let b = t.acquire(&s).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(t.active_session_count(), 1);
        let calls = AtomicU8::new(0);
        t.with_read_session(&s, async |_, _| {
            if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                Err(TelegramError::Disconnected)
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert!(!Arc::ptr_eq(&a, &t.acquire(&s).unwrap()));
        let writes = AtomicU8::new(0);
        assert!(
            t.with_session(&s, async |_, _| {
                writes.fetch_add(1, Ordering::Relaxed);
                Err::<(), _>(TelegramError::Disconnected)
            })
            .is_err()
        );
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        assert_eq!(t.active_session_count(), 0);
        t.acquire(&s).unwrap();
        t.shutdown();
        assert_eq!(t.active_session_count(), 0);
    }
}
