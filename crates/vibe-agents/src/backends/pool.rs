#![deny(unsafe_code)]
use super::{
    acp::{Client, Dialect, Event},
    third_party::{private_folder, scrub},
    transport::Transport,
};
use crate::launch_seam::{EnvPolicy, LaunchSpec, PromptChannel};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io,
    path::Path,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use tempfile::TempDir;

pub struct Binding<'a> {
    pub version: &'a str,
    pub account: &'a str,
    pub auth_signature: &'a str,
    pub revision: u64,
    pub home: &'a Path,
}
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Debug)]
pub struct Key([u8; 32]);
fn neutral(spec: &mut LaunchSpec) {
    spec.policy = EnvPolicy::Clear;
    spec.prompt = PromptChannel::None;
    scrub(&mut spec.env, true);
    for name in ["NO_PROXY", "no_proxy"] {
        if let Some(value) = spec.env.remove(name) {
            let entries: Vec<_> = value
                .split(',')
                .map(str::trim)
                .filter(|v| !matches!(*v, "" | "localhost" | "127.0.0.1" | "::1" | "[::1]"))
                .collect();
            if !entries.is_empty() {
                spec.env.insert(name.into(), entries.join(","));
            }
        }
    }
}
pub fn key(spec: &mut LaunchSpec, b: &Binding<'_>) -> io::Result<Key> {
    if !b.home.is_absolute() || !Path::new(&spec.program).is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    neutral(spec);
    spec.cwd = b.home.into();
    let mut generation = vec![];
    for arg in std::iter::once(&spec.program).chain(&spec.args) {
        let p = Path::new(arg);
        if p.is_absolute() && p.is_file() {
            generation.push((arg, p.metadata()?.modified()?));
        }
    }
    let data = serde_json::to_vec(&(
        &spec.program,
        &spec.args,
        &spec.env,
        &spec.host_target.0,
        b.home,
        b.version,
        b.account,
        b.auth_signature,
        b.revision,
        generation,
    ))?;
    Ok(Key(Sha256::digest(data).into()))
}
/// The last lease owns process shutdown through the server's Drop implementation.
pub struct Servers<S>(BTreeMap<Key, Weak<S>>);
impl<S> Default for Servers<S> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}
impl<S> Servers<S> {
    pub fn lease(
        &mut self,
        mut spec: LaunchSpec,
        b: &Binding<'_>,
        spawn: impl FnOnce(LaunchSpec) -> io::Result<S>,
    ) -> io::Result<Arc<S>> {
        let k = key(&mut spec, b)?;
        self.0.retain(|_, v| v.strong_count() > 0);
        if let Some(server) = self.0.get(&k).and_then(Weak::upgrade) {
            return Ok(server);
        }
        let server = Arc::new(spawn(spec)?);
        self.0.insert(k, Arc::downgrade(&server));
        Ok(server)
    }
}
struct Worker<T, D> {
    client: Client<T, D>,
    dir: TempDir,
    idle: Instant,
}
impl<T: Transport, D: Dialect> Worker<T, D> {
    fn wait(&mut self, id: u64, deadline: Instant) -> io::Result<String> {
        let mut text = String::new();
        loop {
            let events = self
                .client
                .poll(deadline.saturating_duration_since(Instant::now()))?;
            for event in events {
                match event {
                    Event::Permission(request, _) => {
                        self.client
                            .respond(request, json!({"outcome":{"outcome":"cancelled"}}))?;
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    Event::Update(sid, v) if Some(sid.as_str()) == self.client.active() => {
                        match v["sessionUpdate"].as_str() {
                            Some("agent_message_chunk") => {
                                let chunk = v["content"]["text"]
                                    .as_str()
                                    .ok_or(io::ErrorKind::InvalidData)?;
                                if text.len() + chunk.len() > 8192 {
                                    return Err(io::ErrorKind::InvalidData.into());
                                }
                                text.push_str(chunk)
                            }
                            Some(
                                "usage_update"
                                | "available_commands_update"
                                | "current_mode_update",
                            ) => {}
                            _ => return Err(io::ErrorKind::PermissionDenied.into()),
                        }
                    }
                    Event::Complete(n, _) if n == id => return Ok(text),
                    _ => return Err(io::ErrorKind::InvalidData.into()),
                }
            }
        }
    }
    fn run(&mut self, prompt: &str, fresh: bool, deadline: Instant) -> io::Result<String> {
        if fresh {
            let id = self.client.initialize()?;
            self.wait(id, deadline)?;
        }
        let id = self.client.open(
            self.dir
                .path()
                .to_str()
                .ok_or(io::ErrorKind::InvalidInput)?,
        )?;
        self.wait(id, deadline)?;
        let id = self.client.prompt(prompt, &[])?;
        self.wait(id, deadline)
    }
}
/// One warm process per binding, at most four overall. Call `expire` on the host sweep.
pub struct Sidecars<T: Transport, D: Dialect> {
    warm: BTreeMap<Key, Worker<T, D>>,
    failures: BTreeMap<Key, (u8, Instant)>,
}
impl<T: Transport, D: Dialect> Default for Sidecars<T, D> {
    fn default() -> Self {
        Self {
            warm: BTreeMap::new(),
            failures: BTreeMap::new(),
        }
    }
}
impl<T: Transport, D: Dialect> Sidecars<T, D> {
    pub fn expire(&mut self) {
        self.warm.retain(|_, w| {
            if w.idle.elapsed() >= Duration::from_secs(60) {
                let _ = w.client.shutdown();
                false
            } else {
                true
            }
        });
        self.failures
            .retain(|_, (_, t)| t.elapsed() < Duration::from_secs(30));
    }
    pub fn suggest(
        &mut self,
        mut spec: LaunchSpec,
        b: &Binding<'_>,
        prompt: &str,
        spawn: impl FnOnce(LaunchSpec) -> io::Result<Client<T, D>>,
    ) -> io::Result<String> {
        self.expire();
        let k = key(&mut spec, b)?;
        if self.failures.get(&k).is_some_and(|(n, _)| *n >= 3) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        let result = (|| {
            let fresh = !self.warm.contains_key(&k);
            let mut worker = if let Some(worker) = self.warm.remove(&k) {
                worker
            } else {
                let dir = private_folder()?;
                spec.cwd = dir.path().to_owned();
                Worker {
                    client: spawn(spec)?,
                    dir,
                    idle: Instant::now(),
                }
            };
            let result = worker.run(prompt, fresh, deadline);
            if result.is_ok() && self.warm.len() < 4 {
                worker.idle = Instant::now();
                self.warm.insert(k, worker);
            } else {
                let _ = worker.client.shutdown();
            }
            result
        })();
        if result.is_err() {
            let entry = self.failures.entry(k).or_insert((0, Instant::now()));
            entry.0 += 1;
            entry.1 = Instant::now();
        } else {
            self.failures.remove(&k);
        }
        result
    }
    pub fn shutdown(&mut self) {
        for (_, mut w) in std::mem::take(&mut self.warm) {
            let _ = w.client.shutdown();
        }
        self.failures.clear();
    }
}
impl<T: Transport, D: Dialect> Drop for Sidecars<T, D> {
    fn drop(&mut self) {
        self.shutdown()
    }
}
