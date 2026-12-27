#![deny(unsafe_code)]
use super::{Bridge, Code, Session, Value, json};
use crate::{AttentionState, delivery::*};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub(super) type StructuredTransport = Box<dyn FnMut(&str, &Request) -> Result<(), Refusal> + Send>;

#[derive(Default)]
pub(super) struct Mailbox {
    engine: Option<DeliveryEngine>,
    receipt: Option<Receipt>,
    state: Option<AttentionState>,
    turn_id: Option<String>,
    pub(super) armed_service_turn: Option<String>,
    pub(super) turn_seq: u64,
    staged: Vec<String>,
    manual: std::collections::BTreeSet<String>,
}

fn engine_port_state(state: AttentionState) -> AttentionState {
    if state == AttentionState::Review {
        AttentionState::Idle
    } else {
        state
    }
}

struct ServicePermissionWatch<'a> {
    service: Option<&'a crate::AgentsService>,
    session: &'a mut dyn Session,
    id: &'a str,
    subscribed: bool,
    remaining_ms: u64,
    exhausted: bool,
}
impl holds::PermissionWatch for ServicePermissionWatch<'_> {
    fn subscribe(&mut self) {
        self.subscribed = true;
    }
    fn blocked(&mut self) -> Result<bool, Refusal> {
        if self.session.exited().map_err(|_| Refusal::NoProcess)? {
            return Err(Refusal::NoProcess);
        }
        let asking = match self
            .service
            .and_then(|s| s.update(|e, _| e.get(&self.id.into()).cloned()).ok())
            .flatten()
        {
            Some(rec) if rec.ended => return Err(Refusal::NoProcess),
            Some(rec) => rec.attention_state == AttentionState::Asking,
            None => true,
        };
        if !asking {
            return Ok(false);
        }
        if self.exhausted {
            return Err(Refusal::Permission);
        }
        Ok(true)
    }
    fn wait_for_change(&mut self, timeout_ms: u64) {
        if self.remaining_ms == 0 {
            self.exhausted = true;
            return;
        }
        let step = self.remaining_ms.min(timeout_ms).min(25);
        std::thread::sleep(Duration::from_millis(step));
        self.remaining_ms = self.remaining_ms.saturating_sub(step);
    }
}

struct Live<'a> {
    pane_id: &'a str,
    session: &'a mut dyn Session,
    state: AttentionState,
    structured_capable: bool,
    transport: Option<&'a mut StructuredTransport>,
    started: Instant,
    epoch: u64,
    receipt: &'a mut Option<Receipt>,
    directory: Option<PathBuf>,
}
impl Port for Live<'_> {
    fn now(&self) -> u64 {
        self.epoch + self.started.elapsed().as_millis() as u64
    }
    fn frame(&mut self) -> Result<Frame, Refusal> {
        if self.session.exited().map_err(|_| Refusal::NoProcess)? {
            return Err(Refusal::NoProcess);
        }
        let seq = self.session.output_seq();
        let terminal = self.session.screen();
        let t = terminal.lock().map_err(|_| Refusal::NoProcess)?;
        let screen = t.grid().clean_copy();
        let row = t
            .grid()
            .rows
            .get(t.grid().y)
            .map(|row| {
                row.cells
                    .iter()
                    .filter(|c| !c.continuation)
                    .map(|c| {
                        if c.text.is_empty() {
                            " "
                        } else {
                            c.text.as_str()
                        }
                    })
                    .collect::<String>()
            })
            .unwrap_or_default();
        let draft = ["❯ ", "› ", "> "].iter().find_map(|prefix| {
            row.trim_start()
                .strip_prefix(prefix)
                .map(|s| s.trim_end().to_owned())
        });
        Ok(Frame {
            state: engine_port_state(self.state),
            incarnation: 1,
            generation: 1,
            working_sequence: 0,
            grid_sequence: seq,
            screen,
            draft,
            quiet_ack: false,
            unseen_approval: false,
        })
    }
    fn wait(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn input(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    fn structured(&mut self, req: &Request) -> Result<bool, Refusal> {
        if !self.structured_capable {
            return Ok(false);
        }
        if let Some(transport) = self.transport.as_deref_mut() {
            transport(self.pane_id, req)?;
            return Ok(true);
        }
        Ok(false)
    }
    fn write(&mut self, mut bytes: &[u8]) -> Result<(), Refusal> {
        while !bytes.is_empty() {
            let n = self
                .session
                .write(bytes)
                .map_err(|_| Refusal::NotWritable)?;
            if n == 0 {
                return Err(Refusal::NotWritable);
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }
    fn save(&mut self, r: &Receipt) -> Result<(), Refusal> {
        if let Some(dir) = &self.directory {
            r.persist(&receipt_path(dir, self.pane_id, &r.request_id))
                .map_err(|_| Refusal::Storage)?;
        }
        *self.receipt = Some(serde_json::from_value(json!(r)).map_err(|_| Refusal::Storage)?);
        Ok(())
    }
}
impl Mailbox {
    pub(super) fn rescue(&mut self, id: &str, pocket: &mut crate::transfer::KarmanStore) {
        if let Some(engine) = &mut self.engine
            && engine.rescue(pocket).is_err()
        {
            eprintln!("failed to retire delivery queue for {id}");
        }
    }
    fn has_queued(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|e| !e.queue.list().is_empty())
    }
}
impl Bridge {
    fn resolve_delivery_context(
        &self,
        id: &str,
        fallback: AttentionState,
    ) -> (AttentionState, bool, Option<String>) {
        let row_structured = self
            .live
            .get(id)
            .is_some_and(|e| e.row["structured"] == true);
        if let Some(service) = &self.service
            && let Ok(Some(rec)) = service.update(|e, _| e.get(&id.into()).cloned())
        {
            let turn = rec.turn_id.as_ref().map(|t| t.0.clone());
            let structured = rec.owner.structured || row_structured;
            let state = if rec.ended {
                AttentionState::Exited
            } else if rec.source.is_some() {
                rec.attention_state
            } else {
                fallback
            };
            return (state, structured, turn);
        }
        (fallback, row_structured, None)
    }
    fn sync_service_turn_stop(&mut self, id: &str, state: AttentionState, turn: Option<&str>) {
        let should_clear = self.live.get(id).is_some_and(|e| {
            let turn_changed = turn.is_some() && e.mail.turn_id.as_deref() != turn;
            let active_turn_settled = e.mail.armed_service_turn.is_some()
                && matches!(state, AttentionState::Idle | AttentionState::Review);
            turn_changed || active_turn_settled
        });
        if should_clear {
            self.clear_turn_stop(id);
        }
    }
    pub(super) fn flush_service_deliveries(&mut self) {
        let Some(service) = &self.service else { return };
        if let Err(e) = service.deliveries().and_then(|batch| {
            if batch.is_empty() {
                return Ok(());
            }
            service.with_hook_events(|events| {
                for effect in batch {
                    if effect.bell.is_some() || effect.osc.is_some() {
                        events.emit(
                            &json!({"type":"pty_attention", "bell":effect.bell, "osc":effect.osc}),
                        );
                    }
                }
            })
        }) {
            eprintln!("agent notifications: {e}");
        }
        let ids: Vec<String> = self
            .live
            .iter()
            .filter_map(|(id, e)| e.mail.has_queued().then(|| id.clone()))
            .collect();
        for id in ids {
            let (state, structured, turn) =
                self.resolve_delivery_context(&id, AttentionState::Unknown);
            self.sync_service_turn_stop(&id, state, turn.as_deref());
            let now_ms = self.now_ms();
            if !matches!(state, AttentionState::Idle | AttentionState::Review)
                || self.stops.holding(&id, now_ms)
            {
                if let Some(entry) = self.live.get_mut(&id) {
                    entry.mail.state = Some(state);
                    if turn.is_some() {
                        entry.mail.turn_id = turn;
                    }
                }
                continue;
            }
            let Some(entry) = self.live.get_mut(&id) else {
                continue;
            };
            let Some(session) = self.host.session(&id) else {
                continue;
            };
            entry.mail.state = Some(state);
            if turn.is_some() {
                entry.mail.turn_id = turn;
            }
            let Some(engine) = entry.mail.engine.as_mut() else {
                continue;
            };
            if engine.observe(state).unwrap_or(false) {
                entry.mail.staged.clear();
            }
            let mut port = Live {
                pane_id: &id,
                session,
                state,
                structured_capable: structured,
                transport: self.structured_transport.as_mut(),
                started: Instant::now(),
                epoch: now_ms,
                receipt: &mut entry.mail.receipt,
                directory: self.receipts.clone(),
            };
            if engine
                .queue
                .list()
                .front()
                .is_some_and(|r| entry.mail.manual.contains(&r.id))
            {
                continue;
            }
            if let Ok(Some(r)) = engine.on_idle(&mut port, &self.stops)
                && r.input_accepted
            {
                entry.mail.staged.push(r.request_id);
            }
        }
    }
    pub(super) fn deliver_rpc(&mut self, method: &str, p: &Value) -> Result<Value, Code> {
        let id = p["id"].as_str().ok_or("invalid_argument")?;
        if let Some(root) = self.receipts.clone() {
            self.configure_transfer_store(&root)
                .map_err(|_| "storage")?;
        }
        if method == "delivery.observe"
            && let Some(key) = p["request"].as_str()
        {
            return self.receipt(id, key);
        }
        let requested_state: AttentionState =
            serde_json::from_value(p["state"].clone()).unwrap_or(AttentionState::Unknown);
        let (mut state, structured, turn) = self.resolve_delivery_context(id, requested_state);
        self.sync_service_turn_stop(id, state, turn.as_deref());
        let cancelled = p["cancelled"] == true;
        let interrupt =
            method == "delivery.send" && p["interrupt"] == true && state == AttentionState::Working;
        if cancelled {
            self.arm_turn_stop(id);
        }
        if p["turnEnded"] == true || p["promptSettled"] == true {
            self.clear_turn_stop(id);
        }
        let now_ms = self.now_ms();
        let entry = self.live.get_mut(id).ok_or("pty_missing")?;
        let session = self.host.session(id).ok_or("pty_missing")?;
        if turn.is_some() {
            entry.mail.turn_id = turn;
        }
        let mailbox = &mut entry.mail;
        let engine = mailbox.engine.get_or_insert_with(|| {
            let root = std::path::Path::new(entry.row["cwd"].as_str().unwrap_or_default());
            if root.join(".vibe/tmp/prompts").is_dir() {
                let _ = offload::sweep(root, std::time::SystemTime::now());
            }
            DeliveryEngine::new(
                id,
                entry.row["cwd"].as_str().unwrap_or_default().into(),
                entry.row["provider"].as_str().unwrap_or_default(),
            )
        });
        let index = || {
            p["index"]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .ok_or("invalid_argument")
        };
        let text = || {
            p["text"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 16 * 1024 * 1024)
                .ok_or("invalid_argument")
        };
        match method {
            "delivery.queue.list" => (),
            "delivery.queue.edit" => engine
                .queue
                .edit(index()?, text()?.into())
                .ok_or("invalid_argument")?,
            "delivery.queue.remove" => {
                let removed = engine.queue.cancel(index()?).ok_or("invalid_argument")?;
                mailbox.manual.remove(&removed.id);
            }
            "delivery.queue.reorder" => engine
                .queue
                .shift(index()?, p["up"] == true)
                .ok_or("invalid_argument")?,
            "delivery.send" | "delivery.observe" => {
                if method == "delivery.observe"
                    && let Some(key) = p["release"].as_str()
                    && !mailbox.manual.remove(key)
                {
                    return Err("invalid_argument");
                }
                if state == AttentionState::Asking {
                    let mut watch = ServicePermissionWatch {
                        service: self.service.as_ref(),
                        session,
                        id,
                        subscribed: false,
                        remaining_ms: p["waitPermissionMs"].as_u64().unwrap_or(0).min(5000),
                        exhausted: false,
                    };
                    match holds::wait_permission(&mut watch) {
                        Ok(()) => {
                            if let Some(service) = &self.service
                                && let Ok(Some(rec)) =
                                    service.update(|e, _| e.get(&id.into()).cloned())
                                && !rec.ended
                            {
                                state = rec.attention_state;
                            }
                        }
                        Err(Refusal::Permission) => state = AttentionState::Asking,
                        Err(_) => return Err("delivery_refused"),
                    }
                }
                let previous = mailbox.state.replace(state);
                if cancelled || p["turnEnded"] == true {
                    engine.finish_turn().map_err(|_| "storage")?;
                    mailbox.staged.clear();
                } else if engine.observe(state).map_err(|_| "storage")? {
                    mailbox.staged.clear();
                }
                let mut port = Live {
                    pane_id: id,
                    session,
                    state,
                    structured_capable: structured,
                    transport: self.structured_transport.as_mut(),
                    started: Instant::now(),
                    epoch: now_ms,
                    receipt: &mut mailbox.receipt,
                    directory: self.receipts.clone(),
                };
                let ready = matches!(state, AttentionState::Idle | AttentionState::Review);
                let was_ready = previous.is_some_and(|prev| {
                    matches!(prev, AttentionState::Idle | AttentionState::Review)
                });
                let result = if cancelled {
                    Ok(None)
                } else if method == "delivery.send" {
                    if engine.queue.list().len() >= 50 {
                        return Err("queue_full");
                    }
                    engine.configure(
                        p["settleMs"].as_u64(),
                        p["threshold"].as_u64(),
                        p["file"] == true,
                    );
                    let req = Request {
                        id: match p.get("request") {
                            Some(v) => {
                                let key = v.as_str().ok_or("invalid_argument")?;
                                validate_key(key)?;
                                if self
                                    .receipts
                                    .as_ref()
                                    .is_some_and(|dir| receipt_path(dir, id, key).exists())
                                {
                                    return Err("request_conflict");
                                }
                                key.into()
                            }
                            None => super::nonce().map_err(|_| "storage")?,
                        },
                        text: text()?.into(),
                        mode: if p["submit"] == true {
                            DeliveryMode::SubmitNow
                        } else {
                            DeliveryMode::Insert
                        },
                        human: p["human"] == true,
                    };
                    engine.deliver(&mut port, &self.stops, req).map(Some)
                } else if ready
                    && !engine
                        .queue
                        .list()
                        .front()
                        .is_some_and(|r| mailbox.manual.contains(&r.id))
                    && (!was_ready || !engine.queue.list().is_empty())
                {
                    engine.on_idle(&mut port, &self.stops)
                } else {
                    Ok(None)
                };
                if let Some(r) = result.map_err(|_| "delivery_refused")? {
                    if r.held == Some(Hold::Unknown) {
                        mailbox.manual.insert(r.request_id.clone());
                    }
                    if r.input_accepted {
                        mailbox.staged.push(r.request_id);
                    }
                    if interrupt && r.held == Some(Hold::Working) {
                        if session.write(b"\x03").map_err(|_| "interrupt_failed")? != 1 {
                            return Err("interrupt_failed");
                        }
                        if let Some(service) = &self.service {
                            let _ = service
                                .update(|engine, now| engine.record_cancel_intent(&id.into(), now));
                        }
                    }
                }
            }
            _ => return Err("method_not_supported"),
        }
        let queue: Vec<_> = engine
            .queue
            .list()
            .iter()
            .map(|r| json!({"id":r.id,"text":r.text,"submit":r.mode==DeliveryMode::SubmitNow}))
            .collect();
        let response = json!({"queue":queue,"receipt":mailbox.receipt,"pendingTurn":!mailbox.staged.is_empty()});
        if interrupt && response["receipt"]["held"] == "working" {
            self.arm_turn_stop(id);
        }
        Ok(response)
    }
}

fn receipt_path(root: &std::path::Path, pane: &str, key: &str) -> PathBuf {
    root.join(format!(
        "delivery-{}.json",
        crate::orchestration::hash(format!("{pane}\0{key}"))
    ))
}
fn validate_key(s: &str) -> Result<(), Code> {
    if s.is_empty()
        || s.len() > 128
        || !s
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return Err("invalid_argument");
    }
    Ok(())
}
impl Bridge {
    fn receipt(&self, id: &str, key: &str) -> Result<Value, Code> {
        validate_key(key)?;
        if let Some(r) = self
            .live
            .get(id)
            .and_then(|e| e.mail.receipt.as_ref())
            .filter(|r| r.request_id == key)
        {
            return Ok(json!({"receipt":r}));
        }
        let dir = self.receipts.as_ref().ok_or("receipt_missing")?;
        let path = receipt_path(dir, id, key);
        let file = std::fs::File::open(path).map_err(|_| "receipt_missing")?;
        let r: Receipt = serde_json::from_reader(file).map_err(|_| "storage")?;
        if r.request_id != key {
            return Err("receipt_missing");
        }
        Ok(json!({"receipt":r}))
    }
}

#[test]
fn service_terminal_delivery_drains_once() {
    use crate::attention::{DeliveryConfig, Osc};
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::base("owner", super::Limit::resolve(None).unwrap()).unwrap();
    let service = crate::AgentsService::held(tmp.path().into(), []).unwrap();
    let id = service
        .with_hook_events(|events| {
            let id = events
                .subscribe("desk", super::Caller::Owner, &Value::Null, |_| Value::Null)
                .unwrap();
            events.next("desk", &id).unwrap();
            id
        })
        .unwrap();
    service.seed_test_bells(&["nine", "seven"]);
    for (agent, protocol) in [("nine", Osc::Nine), ("seven", Osc::SevenSevenSeven)] {
        service
            .configure(
                DeliveryConfig {
                    bell: true,
                    osc: Some(protocol),
                    ..Default::default()
                },
                Default::default(),
            )
            .unwrap();
        service.poll_bell(agent, "ready");
    }
    b.service = Some(service);
    b.flush_service_deliveries();
    b.flush_service_deliveries();
    let service = b.service.as_ref().unwrap();
    assert!(service.deliveries().unwrap().is_empty());
    service
        .with_hook_events(|events| {
            for prefix in ["9;", "777;notify;vibevm;"] {
                let (event, dropped) = events.next("desk", &id).unwrap();
                assert_eq!(dropped, 0);
                assert_eq!(event["type"], "pty_attention");
                assert_eq!(event["bell"], "\x07");
                assert_eq!(event["osc"], format!("\x1b]{prefix}ready\x1b\\"));
            }
            assert!(events.next("desk", &id).is_none());
        })
        .unwrap();
}
