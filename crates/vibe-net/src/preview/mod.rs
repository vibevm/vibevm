#![deny(unsafe_code)]
//! Menu-triggered text metadata and a separate, HTTPS-only document image channel.
pub mod guard;
pub mod html;
pub mod image;
pub mod route;
use crate::proxy_policy::{Env, Session};
use html::Metadata;
use route::Context;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use url::Url;
struct Entry<T> {
    key: String,
    value: T,
    until: Instant,
    size: usize,
}
struct Cache<T> {
    generation: u64,
    entries: VecDeque<Entry<T>>,
    bytes: usize,
}
impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self {
            generation: 0,
            entries: VecDeque::new(),
            bytes: 0,
        }
    }
}
impl<T: Clone> Cache<T> {
    fn get(&mut self, key: &str, g: u64) -> Option<T> {
        if g != self.generation {
            self.entries.clear();
            self.bytes = 0;
            self.generation = g
        }
        self.entries
            .iter()
            .find(|e| e.key == key && e.until > Instant::now())
            .map(|e| e.value.clone())
    }
    fn put(&mut self, key: String, g: u64, value: T, size: usize, ttl: u64) {
        if self.generation != g {
            return;
        }
        let size = size + key.len();
        if size > 20 * 1024 * 1024 {
            return;
        }
        while self.entries.len() >= 300 || self.bytes + size > 20 * 1024 * 1024 {
            self.bytes -= self.entries.pop_front().unwrap().size
        }
        self.entries.push_back(Entry {
            key,
            value,
            until: Instant::now() + Duration::from_secs(ttl),
            size,
        });
        self.bytes += size
    }
}
pub struct Previews {
    ctx: Arc<Context>,
    pages: Mutex<Cache<Option<Metadata>>>,
    images: Mutex<Cache<Vec<u8>>>,
    parsers: Arc<image::Pool>,
    downloads: Arc<image::Pool>,
}
impl Previews {
    pub fn new(session: Arc<Session>, env: Env) -> Self {
        Self::with_context(Context {
            session,
            env,
            fallback: None,
            transport: Arc::new(route::Http),
        })
    }
    pub fn with_context(ctx: Context) -> Self {
        Self {
            ctx: Arc::new(ctx),
            pages: Default::default(),
            images: Default::default(),
            parsers: Default::default(),
            downloads: Default::default(),
        }
    }
    fn run<T: Send + 'static>(
        &self,
        pool: &Arc<image::Pool>,
        g: u64,
        work: impl FnOnce(&Context, Instant) -> T + Send + 'static,
    ) -> Option<T> {
        let end = Instant::now() + Duration::from_secs(5);
        let ctx = self.ctx.clone();
        let permit = pool.acquire(end)?;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .spawn(move || {
                let _slot = permit;
                if ctx.check(g, end).is_ok() {
                    let _ = tx.send(work(&ctx, end));
                }
            })
            .ok()?;
        loop {
            self.ctx.check(g, end).ok()?;
            match rx.recv_timeout(Duration::from_millis(5)) {
                Ok(value) => {
                    self.ctx.check(g, end).ok()?;
                    return Some(value);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
                Err(_) => (),
            }
        }
    }
    pub fn page(&self, mut url: Url) -> Option<Metadata> {
        url.set_fragment(None);
        let (g, _) = self.ctx.session.ready()?;
        let key = url.to_string();
        if let Some(v) = self.pages.lock().ok()?.get(&key, g) {
            self.ctx
                .check(g, Instant::now() + Duration::from_secs(5))
                .ok()?;
            return v;
        }
        let result = self.run(&self.parsers, g, move |ctx, end| {
            let (u, h) = ctx.fetch(url, false, g, end).ok()?;
            html::read(h.body, &h.mime, u.as_str())
        })?;
        self.pages.lock().ok()?.put(
            key,
            g,
            result.clone(),
            result.as_ref().map_or(0, Metadata::size),
            if result.is_some() { 600 } else { 60 },
        );
        result
    }
    pub fn document(&self, mut url: Url, budget: usize) -> Option<Vec<u8>> {
        url.set_fragment(None);
        let (g, _) = self.ctx.session.ready()?;
        let key = url.to_string();
        if let Some(v) = self.images.lock().ok()?.get(&key, g) {
            self.ctx
                .check(g, Instant::now() + Duration::from_secs(5))
                .ok()?;
            return (v.len() <= budget).then_some(v);
        }
        let data = self.run(&self.downloads, g, move |ctx, end| {
            let (_, h) = ctx.fetch(url, true, g, end).ok()?;
            image::read(image::Kind::Document(budget), &h.mime, h.length, h.body)
        })??;
        self.images
            .lock()
            .ok()?
            .put(key, g, data.clone(), data.len(), 600);
        Some(data)
    }
}
#[cfg(test)]
mod tests;
