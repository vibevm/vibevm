#![deny(unsafe_code)]
//! One live reducer per private state directory. Clients acquire its projection
//! lock only for one read or edit; the listener retains the live reducer.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use crate::{
    attention::*,
    hooks::{normalize::Normalizer, server::HookServer},
    status::store::Store,
    *,
};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn wall() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
struct Live {
    engine: StatusEngine,
    normalizer: Normalizer,
    router: Router,
    sync: BTreeMap<HostId, DirectSync>,
    revisions: BTreeMap<EventId, u64>,
    contexts: BTreeMap<AgentId, Context>,
    deliveries: VecDeque<Delivery>,
    dir: PathBuf,
    started: Instant,
    epoch: u64,
    serial: u64,
    current: BTreeMap<AgentId, (AttentionState, Option<TurnId>, u64, EventId)>,
    _lease: File,
}
impl Live {
    // Effects are transient; status and unread marks remain authoritative.
    fn enqueue(&mut self, delivery: Delivery) {
        if self.deliveries.len() == 256 {
            self.deliveries.pop_front();
        }
        self.deliveries.push_back(delivery);
    }
    fn transaction<T>(
        &mut self,
        apply: impl FnOnce(&mut StatusEngine, &mut Normalizer, u64) -> T,
    ) -> io::Result<T> {
        let t = wall();
        let (mut store, disk) = Store::projection(&self.dir.join("status.json"), t);
        if store.disabled() {
            return Err(io::Error::other("status projection busy or invalid"));
        }
        let path = self.dir.join("marks.json");
        let mut marks = if path.try_exists()? {
            ActivityMarksStore::load(&path)?
        } else {
            ActivityMarksStore::default()
        };
        // Keep deadlines monotonic while projecting timestamps on the UI wall-clock scale.
        let now = self
            .epoch
            .saturating_add(self.started.elapsed().as_millis() as u64);
        // Observe edits from short-lived CLI/MCP clients before the next turn.
        for row in disk.snapshot().rows {
            let id = &row.owner.id;
            if row.checked
                && self.engine.get(id).is_some_and(|r| {
                    !r.checked
                        && r.owner.launch_token == row.owner.launch_token
                        && r.turn_id == row.turn_id
                })
            {
                mark_agent_checked(&mut self.engine, id, now)
            }
        }
        for item in marks.snapshot(None).items.into_values().flatten() {
            if self
                .revisions
                .insert(item.event_id.clone(), item.revision)
                .unwrap_or(0)
                < item.revision
            {
                self.sync
                    .entry(item.host_id.clone())
                    .or_insert_with(|| DirectSync::new(item.host_id.clone()))
                    .enqueue(item.patch(), now);
            }
        }
        let result = apply(&mut self.engine, &mut self.normalizer, now);
        for event in self.engine.drain_events() {
            let StatusEvent::Upsert(row) = &event else {
                if let StatusEvent::Removed(id) = &event {
                    self.current.remove(id);
                    self.contexts.remove(id);
                    self.normalizer.forget(id);
                }
                self.router.event(&event, Context::default(), false, t);
                continue;
            };
            let id = &row.owner.id;
            let key = self
                .current
                .entry(id.clone())
                .or_insert_with(|| (AttentionState::Unknown, None, 0, EventId(String::new())));
            if key.3.0.is_empty()
                || key.0 != row.attention_state
                || key.1 != row.turn_id
                || key.2 != row.state_started_ms
            {
                self.serial += 1;
                *key = (
                    row.attention_state,
                    row.turn_id.clone(),
                    row.state_started_ms,
                    EventId(format!(
                        "{}-{}-{}",
                        row.owner.workspace.host.0, self.epoch, self.serial
                    )),
                );
            }
            let context = self.contexts.get(id).copied().unwrap_or_default();
            let mut delivery =
                marks.record_event(&mut self.router, &event, key.3.clone(), context, t, &path)?;
            // Use the FIFO for local effects, not both copies of the notification.
            let pending = self.router.drain_deliveries().pop();
            delivery.bell = pending.as_ref().and_then(|d| d.bell);
            delivery.osc = pending.and_then(|d| d.osc);
            if delivery.unread
                || delivery.bell.is_some()
                || delivery.osc.is_some()
                || delivery.phone.is_some()
            {
                self.enqueue(delivery)
            }
        }
        if !store.flush(&self.engine, t) {
            return Err(io::Error::other("status projection write failed"));
        }
        Ok(result)
    }
}

/// Host-facing facade. Register verified owners before opening ingress. Keep
/// endpoint private; only supply it to consented launch overlays.
pub struct AgentsService {
    server: HookServer,
    subscription: String,
    live: Arc<Mutex<Live>>,
}
impl AgentsService {
    pub fn held(dir: PathBuf, owners: impl IntoIterator<Item = PaneOwner>) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let lease = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("host.lock"))?;
        lease.try_lock()?;
        let t = wall();
        let (mut store, mut engine) = Store::open(&dir.join("status.json"), t, |_| false);
        if store.disabled() {
            return Err(io::Error::other("status cache busy or invalid"));
        }
        let mut router = Router::default();
        router.apply_preferences(&crate::sessions::history::global_agents().unwrap_or_default());
        router.seed(&engine.snapshot(), t);
        let config = std::mem::take(&mut router.config);
        for owner in owners {
            if engine
                .get(&owner.id)
                .is_some_and(|r| r.owner == owner && !r.ended)
            {
                continue;
            }
            if !engine.register(owner, t) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        }
        if !store.flush(&engine, t) {
            return Err(io::Error::other("initial status write failed"));
        }
        drop(store);
        engine.drain_events();
        let subscription = engine
            .hook_events()
            .subscribe(
                "workspace",
                state_api::rpc::Caller::Owner,
                &serde_json::Value::Null,
                |_| serde_json::Value::Null,
            )
            .map_err(io::Error::other)?;
        let server = HookServer::held(dir.clone());
        let live = Arc::new(Mutex::new(Live {
            engine,
            router,
            dir,
            normalizer: Normalizer::default(),
            started: Instant::now(),
            epoch: t,
            serial: 0,
            current: BTreeMap::new(),
            deliveries: VecDeque::new(),
            contexts: BTreeMap::new(),
            sync: BTreeMap::new(),
            revisions: BTreeMap::new(),
            _lease: lease,
        }));
        let sink = live.clone();
        server.attach(move |e| {
            sink.lock()
                .map_err(|_| io::Error::other("status service unavailable"))?
                .transaction(|engine, n, now| n.ingest(engine, e, now))
        })?;
        let service = Self {
            server,
            live,
            subscription,
        };
        service.configure(config, BTreeMap::new())?;
        Ok(service)
    }
    fn lock(&self) -> io::Result<std::sync::MutexGuard<'_, Live>> {
        self.live
            .lock()
            .map_err(|_| io::Error::other("status service unavailable"))
    }
    /// Subscribe or dequeue under the same lock as ingress. Do not block or reenter.
    pub fn with_hook_events<T>(
        &self,
        f: impl FnOnce(&mut state_api::events::Events) -> T,
    ) -> io::Result<T> {
        Ok(f(self.lock()?.engine.hook_events()))
    }
    pub fn poll_events(&self) -> io::Result<serde_json::Value> {
        self.with_hook_events(|events| {
            let mut frames = Vec::new();
            let mut dropped = 0;
            let mut bytes = 0;
            while let Some((frame, lost)) = events.next("workspace", &self.subscription) {
                bytes += frame.to_string().len();
                frames.push(frame);
                dropped += lost;
                if bytes >= 256 * 1024 {
                    break;
                }
            }
            serde_json::json!({"frames":frames,"dropped":dropped})
        })
    }
    pub fn last_notified(&self) -> io::Result<Option<NotifiedTarget>> {
        Ok(self.lock()?.router.last_notified().cloned())
    }
    pub fn acknowledge(&self, seen: &NotifiedTarget) -> io::Result<bool> {
        Ok(self.lock()?.router.acknowledge(seen))
    }
    pub fn take_waiting_target(&self, scope: Option<&SetScope>) -> io::Result<Option<Target>> {
        let mut live = self.lock()?;
        let Some(last) = live.router.last_notified().cloned() else {
            return Ok(None);
        };
        let snapshot = live.engine.snapshot();
        // Leave ordinary forward/backward cycling to the workspace.
        Ok(live
            .router
            .take_waiting_target(&snapshot, scope)
            .filter(|target| {
                *target == last.target
                    && snapshot
                        .rows
                        .iter()
                        .any(|r| r.owner.id == target.agent_id && r.attention_state == last.state)
            }))
    }
    pub fn open(&mut self) -> io::Result<()> {
        self.server.open()
    }
    pub fn endpoint(&self) -> Option<&hooks::server::Endpoint> {
        self.server.endpoint()
    }
    /// Apply host observations, including cancel intent and passive OSC frames.
    pub fn update<T>(&self, f: impl FnOnce(&mut StatusEngine, u64) -> T) -> io::Result<T> {
        self.lock()?.transaction(|e, _, now| f(e, now))
    }
    pub(crate) fn working(&self, id: &str) -> bool {
        self.lock().is_ok_and(|l| {
            l.engine
                .get(&id.into())
                .is_some_and(|r| !r.ended && r.attention_state == AttentionState::Working)
        })
    }
    #[cfg(test)]
    pub(crate) fn seed_test_bells(&self, ids: &[&str]) {
        let mut live = self.lock().unwrap();
        live.router
            .apply_preferences(&toml::from_str("attention.notify.shell-bell=true").unwrap());
        for id in ids {
            live.router
                .terminal_bell(&(*id).into(), Context::default(), 0);
        }
    }
    pub(crate) fn bell(&self, id: &AgentId) {
        if let Ok(mut l) = self.lock() {
            let context = l.contexts.get(id).copied().unwrap_or_default();
            l.router.terminal_bell(id, context, wall());
        }
    }
    pub(crate) fn poll_bell(&self, id: &str, title: &str) {
        let Ok(mut l) = self.lock() else { return };
        let id = AgentId::from(id);
        let context = l.contexts.get(&id).copied().unwrap_or_default();
        let pending = l.engine.get(&id).is_some_and(|r| {
            matches!(
                r.attention_state,
                AttentionState::Asking | AttentionState::Review | AttentionState::Failed
            )
        });
        if let Some(text) = l
            .router
            .poll_bell(&id, title, context, pending, false, wall())
            && !context.local_muted
        {
            let config = l.router.config;
            let osc = config.osc.map(|protocol| {
                let text = text.replace(";", ",");
                match protocol {
                    Osc::Nine => format!("\x1b]9;{text}\x1b\\"),
                    Osc::SevenSevenSeven => format!("\x1b]777;notify;vibevm;{text}\x1b\\"),
                }
            });
            l.enqueue(Delivery {
                bell: (config.bell || osc.is_none()).then_some(char::from(7)),
                osc,
                ..Default::default()
            });
        }
    }
    pub fn tick(&self) -> io::Result<()> {
        self.update(StatusEngine::tick)
    }
    pub fn configure(
        &self,
        config: DeliveryConfig,
        contexts: BTreeMap<AgentId, Context>,
    ) -> io::Result<()> {
        let mut l = self.lock()?;
        l.router.config = config;
        l.contexts = contexts;
        Ok(())
    }
    pub fn deliveries(&self) -> io::Result<Vec<Delivery>> {
        Ok(std::mem::take(&mut self.lock()?.deliveries).into())
    }
    pub fn sync<T>(
        &self,
        host: HostId,
        f: impl FnOnce(&mut DirectSync, u64) -> T,
    ) -> io::Result<T> {
        let mut l = self.lock()?;
        let now = l
            .epoch
            .saturating_add(l.started.elapsed().as_millis() as u64);
        Ok(f(
            l.sync
                .entry(host.clone())
                .or_insert_with(|| DirectSync::new(host)),
            now,
        ))
    }
    pub(crate) fn window_title(&self) -> Option<String> {
        if !self.lock().ok()?.router.config.title {
            return None;
        }
        let (_, counts) = self.snapshot().ok()?;
        self.lock().ok()?.router.window_title(&counts)
    }
    pub fn snapshot(&self) -> io::Result<(StatusSnapshot, BadgeSummary)> {
        let l = self.lock()?;
        let (store, disk) = Store::projection(&l.dir.join("status.json"), wall());
        if store.disabled() {
            return Err(io::Error::other("invalid status projection"));
        }
        let snap = disk.snapshot();
        let path = l.dir.join("marks.json");
        let marks = if path.try_exists()? {
            ActivityMarksStore::load(&path)?
        } else {
            ActivityMarksStore::default()
        };
        let counts = BadgeSummary::compute(&snap, &marks, None, wall());
        Ok((snap, counts))
    }
}
