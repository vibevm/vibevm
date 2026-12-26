#![deny(unsafe_code)]
use super::transport::Transport;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    time::{Duration, Instant},
};

pub trait Dialect {
    fn adapt(&self, method: &str, params: Value) -> (String, Value) {
        (method.into(), params)
    }
    fn update(&self, update: Value) -> Value {
        update
    }
    fn boundary(&self, kind: &str) -> bool {
        kind == "plan"
    }
    fn retry(&self, _text: &str) -> bool {
        false
    }
    fn optional_compact(&self) -> bool {
        false
    }
}
pub struct Standard;
impl Dialect for Standard {}
pub struct Agy;
impl Dialect for Agy {
    fn boundary(&self, kind: &str) -> bool {
        matches!(kind, "usage_update" | "plan" | "plan_update")
    }
    fn retry(&self, text: &str) -> bool {
        text.to_ascii_lowercase().starts_with("retrying")
    }
    fn optional_compact(&self) -> bool {
        true
    }
}
#[derive(Debug, PartialEq)]
pub enum Event {
    Update(String, Value),
    Background(String, String),
    Permission(Value, Value),
    Elicitation(Value, Value),
    Complete(u64, Value),
    Failed(u64, i64),
    Unconfirmed(u64),
}
#[derive(Default)]
struct Timeline {
    executing: BTreeSet<String>,
    compact: Option<bool>,
    confirmed: bool,
    reply: bool,
}
pub struct Client<T, D> {
    pub transport: T,
    dialect: D,
    active: Option<String>,
    ready: bool,
    next: u64,
    pending: BTreeMap<u64, (String, String)>,
    sessions: BTreeMap<String, Timeline>,
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
impl<T: Transport, D: Dialect> Client<T, D> {
    pub fn new(transport: T, dialect: D) -> Self {
        Self {
            transport,
            dialect,
            active: None,
            ready: false,
            next: 0,
            pending: BTreeMap::new(),
            sessions: BTreeMap::new(),
        }
    }
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }
    fn request(&mut self, method: &str, params: Value) -> io::Result<u64> {
        if !self.ready && (method != "initialize" || !self.pending.is_empty()) {
            return Err(io::ErrorKind::NotConnected.into());
        }
        self.next += 1;
        let id = self.next;
        let sid = params["sessionId"].as_str().unwrap_or_default().to_owned();
        let (wire, params) = self.dialect.adapt(method, params);
        self.transport
            .send(&json!({"jsonrpc":"2.0","id":id,"method":wire,"params":params}))?;
        self.pending.insert(id, (method.into(), sid));
        Ok(id)
    }
    pub fn initialize(&mut self) -> io::Result<u64> {
        if self.ready {
            return Err(invalid());
        }
        self.request(
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{}}),
        )
    }
    pub fn open(&mut self, cwd: &str) -> io::Result<u64> {
        self.request("session/new", json!({"cwd":cwd,"mcpServers":[]}))
    }
    pub fn resume(&mut self, id: &str, cwd: &str) -> io::Result<u64> {
        self.request(
            "session/load",
            json!({"cwd":cwd,"sessionId":id,"mcpServers":[]}),
        )
    }
    pub fn fork(&mut self, id: &str, cwd: &str) -> io::Result<u64> {
        self.request(
            "session/fork",
            json!({"cwd":cwd,"sessionId":id,"mcpServers":[]}),
        )
    }
    pub fn set_model(&mut self, model: &str) -> io::Result<u64> {
        let id = self.active().ok_or_else(invalid)?;
        self.request("session/set_model", json!({"sessionId":id,"modelId":model}))
    }
    pub fn prompt(&mut self, text: &str, images: &[(&str, &str)]) -> io::Result<u64> {
        let sid = self.active.clone().ok_or_else(invalid)?;
        let mut blocks = vec![json!({"type":"text","text":text})];
        for (mime, data) in images {
            blocks.push(json!({"type":"image","mimeType":mime,"data":data}));
        }
        let compact = text.trim() == "/compact";
        if compact && self.dialect.optional_compact() && self.sessions[&sid].compact == Some(false)
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Agent does not advertise /compact",
            ));
        }
        let id = self.request("session/prompt", json!({"sessionId":sid,"prompt":blocks}))?;
        if compact {
            self.pending.get_mut(&id).unwrap().0 = "compact".into();
        }
        let t = self.sessions.get_mut(&sid).unwrap();
        t.reply = false;
        t.confirmed = false;
        Ok(id)
    }
    pub fn respond(&mut self, id: Value, result: Value) -> io::Result<()> {
        self.transport
            .send(&json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
    pub fn cancel(&mut self, sid: &str) -> io::Result<()> {
        self.transport
            .send(&json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":sid}}))
    }
    pub fn close(&mut self, sid: &str, mut emit: impl FnMut(Event)) -> io::Result<()> {
        if self.active() == Some(sid) {
            self.active = None;
        }
        let id = self.request("session/close", json!({"sessionId":sid}))?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.pending.contains_key(&id) {
            match self.poll(deadline.saturating_duration_since(Instant::now())) {
                Ok(events) => {
                    for event in events {
                        if matches!(event,Event::Failed(n,_) if n==id) {
                            return Err(invalid());
                        }
                        emit(event)
                    }
                }
                Err(e) => {
                    self.pending.remove(&id);
                    if e.kind() == io::ErrorKind::TimedOut {
                        let _ = self.cancel(sid);
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    }
    pub fn shutdown(&mut self) -> io::Result<()> {
        self.pending.clear();
        self.sessions.clear();
        self.active = None;
        self.ready = false;
        self.transport.shutdown()
    }
    pub fn poll(&mut self, timeout: Duration) -> io::Result<Vec<Event>> {
        if timeout.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let v = self.transport.receive(timeout)?;
        if v["jsonrpc"] != "2.0" {
            return Err(invalid());
        }
        let id = v["id"].clone();
        let params = v["params"].clone();
        match v["method"].as_str() {
            Some("session/request_permission") => return Ok(vec![Event::Permission(id, params)]),
            Some("elicitation/create" | "session/elicitation" | "session/request_elicitation") => {
                return Ok(vec![Event::Elicitation(id, params)]);
            }
            Some("session/update") => return self.update(params),
            Some(_) => {
                if !id.is_null() {
                    self.transport.send(&json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported method"}}))?;
                }
                return Ok(vec![]);
            }
            None => {}
        }
        let id = id.as_u64().ok_or_else(invalid)?;
        let (method, sid) = self.pending.remove(&id).ok_or_else(invalid)?;
        if let Some(error) = v.get("error") {
            return Ok(vec![Event::Failed(
                id,
                error["code"].as_i64().unwrap_or(-1),
            )]);
        }
        let result = v.get("result").ok_or_else(invalid)?;
        match method.as_str() {
            "initialize" => {
                if result["protocolVersion"] != 1 {
                    return Err(invalid());
                }
                self.ready = true;
            }
            "session/new" | "session/load" | "session/fork" => {
                let session = result["sessionId"]
                    .as_str()
                    .unwrap_or(if method == "session/load" { &sid } else { "" });
                if session.is_empty() {
                    return Err(invalid());
                }
                self.sessions.entry(session.into()).or_default();
                if method != "session/fork" {
                    self.active = Some(session.into());
                }
            }
            "session/close" => {
                self.sessions.remove(&sid);
            }
            "compact" | "session/prompt" => {
                if let Some(t) = self.sessions.get_mut(&sid) {
                    t.executing.clear();
                    if method == "compact"
                        && !t.confirmed
                        && t.reply
                        && result["stopReason"] == "end_turn"
                    {
                        return Ok(vec![Event::Unconfirmed(id)]);
                    }
                }
            }
            _ => {}
        }
        Ok(vec![Event::Complete(id, result.clone())])
    }
    fn update(&mut self, p: Value) -> io::Result<Vec<Event>> {
        let sid = p["sessionId"].as_str().ok_or_else(invalid)?;
        let update = self.dialect.update(p["update"].clone());
        let kind = update["sessionUpdate"].as_str().ok_or_else(invalid)?;
        let t = self.sessions.entry(sid.into()).or_default();
        let mut events = vec![];
        if self.dialect.boundary(kind) {
            for tool in std::mem::take(&mut t.executing) {
                events.push(Event::Background(sid.into(), tool))
            }
        }
        match kind {
            "tool_call" | "tool_call_update" => {
                let id = update["toolCallId"].as_str().ok_or_else(invalid)?;
                if update["kind"] == "execute" && update["status"] == "in_progress" {
                    t.executing.insert(id.into());
                } else if matches!(
                    update["status"].as_str(),
                    Some("completed" | "failed" | "cancelled")
                ) {
                    t.executing.remove(id);
                }
            }
            "available_commands_update" => {
                t.compact = update["availableCommands"]
                    .as_array()
                    .map(|list| list.iter().any(|c| c["name"] == "compact"))
            }
            "compaction_update" => t.confirmed = update["status"] == "completed",
            "agent_message_chunk" => {
                let text = update["content"]["text"].as_str().unwrap_or_default();
                if self.dialect.retry(text) {
                    return Ok(events);
                }
                t.reply |= !text.trim().is_empty();
            }
            _ => {}
        }
        events.push(Event::Update(sid.into(), update));
        Ok(events)
    }
}
