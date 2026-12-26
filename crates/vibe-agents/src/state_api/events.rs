#![deny(unsafe_code)]
use super::rpc::{Caller, Code};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet, VecDeque};
#[derive(Default, Serialize, Deserialize)]
pub struct View {
    pub active: Option<String>,
    pub stage: Option<String>,
    closed: BTreeSet<String>,
    revision: u64,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Views(Map<String, Map<String, View>>);
impl Views {
    pub fn view(&mut self, client: &str, workspace: &str) -> &mut View {
        self.0
            .entry(client.into())
            .or_default()
            .entry(workspace.into())
            .or_default()
    }
    pub fn close(&mut self, workspace: &str, tab: &str, fallback: Option<String>) {
        for client in self.0.values_mut() {
            if let Some(v) = client.get_mut(workspace) {
                v.closed.insert(tab.into());
                if v.active.as_deref() == Some(tab) {
                    v.active = fallback.clone();
                }
                v.revision += 1;
            }
        }
    }
    pub fn republish(&mut self, workspace: &str, tab: &str) {
        for client in self.0.values_mut() {
            if let Some(v) = client.get_mut(workspace)
                && v.closed.remove(tab)
            {
                v.revision += 1;
            }
        }
    }
}
impl View {
    pub fn select(&mut self, tab: &str, stage: &str) {
        self.closed.remove(tab);
        self.active = Some(tab.into());
        self.stage = Some(stage.into());
        self.revision += 1;
    }
    pub fn project(&self, tabs: &[String], default: &str, version: u64, epoch: &str) -> Value {
        let visible = tabs
            .iter()
            .filter(|t| !self.closed.contains(*t))
            .collect::<Vec<_>>();
        let active = self.active.as_deref().unwrap_or(default);
        json!({"tabs":visible,"selected_tab_id":visible.iter().find(|t|t.as_str()==active).or(visible.first()),"stage":self.stage,"state_revision":version.saturating_add(self.revision),"epoch":format!("{epoch}:navigation")})
    }
}
struct Sub {
    version: u64,
    mobile: bool,
    frames: VecDeque<(usize, Value)>,
    bytes: usize,
    params: usize,
    titles: Map<String, String>,
    omitted: Option<Value>,
    dropped: u64,
}
/// Explicit allowlist: owners and quarantine records contain launch secrets.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Mutation<'a> {
    StatusMutation {
        sequence: u64,
        id: &'a crate::AgentId,
        provider: Option<crate::Tier1Agent>,
        session_id: &'a Option<crate::SessionId>,
        turn_id: &'a Option<crate::TurnId>,
        transcript_path: Option<&'a str>,
        launch_cwd: Option<&'a str>,
        state: crate::BaseState,
        attention_state: crate::AttentionState,
        lead: &'a crate::LeadStatus,
        ended: bool,
    },
}
#[derive(Default)]
pub struct Events {
    status_sequence: u64,
    streams: Map<(String, String), Sub>,
    pub version: u64,
}
impl Events {
    pub(crate) fn emit_status(&mut self, row: &crate::AgentStatusRecord) {
        self.status_sequence += 1;
        if self.streams.is_empty() {
            return;
        }
        self.emit(&json!(Mutation::StatusMutation {
            sequence: self.status_sequence,
            id: &row.owner.id,
            provider: row.owner.provider,
            session_id: &row.owner.session_id,
            turn_id: &row.turn_id,
            transcript_path: row.transcript_path.as_deref(),
            launch_cwd: row.launch_cwd.as_deref(),
            state: row.base_state,
            attention_state: row.attention_state,
            lead: &row.lead,
            ended: row.ended,
        }));
    }
    pub fn subscribe(
        &mut self,
        conn: &str,
        caller: Caller,
        params: &Value,
        capture: impl FnOnce(&mut Self) -> Value,
    ) -> Result<String, Code> {
        if caller == Caller::BotShare {
            return Err("forbidden");
        }
        let params = params.to_string().len();
        let owned = self.streams.iter().filter(|((id, _), _)| id == conn);
        if params > 1048576
            || owned.clone().count() >= 256
            || owned.map(|(_, s)| s.params).sum::<usize>() + params > 16777216
        {
            return Err("host_overloaded");
        }
        self.version += 1;
        let id = format!("runtime-client-events-{conn}-{}", self.version);
        let key = (conn.to_owned(), id.clone());
        self.streams.insert(
            key.clone(),
            Sub {
                version: self.version,
                mobile: matches!(caller, Caller::Mobile | Caller::MobileDelegated),
                frames: VecDeque::new(),
                params,
                bytes: 0,
                titles: Map::new(),
                omitted: None,
                dropped: 0,
            },
        );
        let snapshot = capture(self);
        let ready = json!({"type":"ready","subscriptionId":id,"snapshot":snapshot});
        let size = ready.to_string().len();
        let s = self.streams.get_mut(&key).ok_or("vibe_daemon_offline")?;
        if size > if s.mobile { 655360 } else { 1048576 } || s.bytes + size > 16777216 {
            self.streams.remove(&key);
            return Err("reply_too_large");
        }
        s.bytes += size;
        s.frames.push_front((size, ready));
        Ok(id)
    }
    pub fn emit(&mut self, event: &Value) {
        if event["partition"] == "shared:homes" {
            return;
        }
        for s in self.streams.values_mut() {
            let kind = event["type"].as_str().unwrap_or_default();
            if s.mobile
                && matches!(
                    kind,
                    "pty_effects" | "swarm_updated" | "marks_updated" | "pty_attention"
                )
            {
                continue;
            }
            let mut frame = event.clone();
            let mut size = frame.to_string().len();
            let mut omission = None;
            if s.mobile && size > 636 * 1024 && frame.get("sender_links").is_some() {
                frame.as_object_mut().unwrap().remove("sender_links");
                let rev = event["revision"].clone();
                if s.omitted.as_ref() != Some(&rev) {
                    frame["sender_links_trimmed"] = rev.clone();
                }
                omission = Some(rev);
                size = frame.to_string().len();
            }
            if size > if s.mobile { 655360 } else { 1048576 }
                || s.bytes + size > 16777216
                || s.frames.len() >= 256
            {
                s.dropped += 1;
                continue;
            }
            if let (Some(pty), Some(title)) = (event["ptyId"].as_str(), event["title"].as_str()) {
                if s.titles.get(pty).is_some_and(|x| x == title) {
                    continue;
                }
                s.titles.insert(pty.into(), title.into());
            }
            if kind == "tabs" {
                s.omitted = omission;
            }
            s.bytes += size;
            s.frames.push_back((size, frame));
        }
    }
    pub fn next(&mut self, conn: &str, id: &str) -> Option<(Value, u64)> {
        let s = self.streams.get_mut(&(conn.into(), id.into()))?;
        let (n, v) = s.frames.pop_front()?;
        s.bytes -= n;
        Some((v, std::mem::take(&mut s.dropped)))
    }
    pub fn unsubscribe(&mut self, conn: &str, id: &str, through: u64) -> Option<Value> {
        let key = (conn.into(), id.into());
        if self.streams.get(&key)?.version > through {
            return None;
        }
        self.streams.remove(&key);
        Some(json!({"type":"end"}))
    }
    pub fn disconnect(&mut self, conn: &str) {
        self.streams.retain(|(owner, _), _| owner != conn)
    }
}
#[derive(Default)]
pub struct Channels {
    active: BTreeSet<u32>,
    ever: bool,
    pub dropped: u64,
}
impl Channels {
    const MAX_PAYLOAD: usize = 8_388_518;
    pub fn open(&mut self, id: &Value, capabilities: &BTreeSet<String>) -> Result<bool, Code> {
        if !capabilities.contains("rpc.binary-channels.v1") {
            return Err("bad_request");
        }
        let n = id
            .as_u64()
            .filter(|n| (1..=u32::MAX as u64).contains(n))
            .ok_or("bad_request")? as u32;
        if self.active.contains(&n) {
            return Ok(false);
        }
        if self.active.len() >= 256 {
            return Err("host_overloaded");
        }
        self.ever = true;
        Ok(self.active.insert(n))
    }
    pub fn send(
        &mut self,
        id: u32,
        payload: &[u8],
        backlog: usize,
        lossy: bool,
    ) -> Result<Vec<u8>, Code> {
        if payload.len() > Self::MAX_PAYLOAD || !self.active.contains(&id) {
            return Err("bad_request");
        }
        if lossy && backlog > 524288 {
            self.dropped += 1;
            return Err("backlogged");
        }
        let mut v = b"VC".to_vec();
        v.extend(id.to_be_bytes());
        v.extend([0x10, 1, 0, 0]);
        v.extend(payload);
        Ok(v)
    }
    pub fn route<'a>(&mut self, bytes: &'a [u8]) -> Option<(Option<u32>, &'a [u8])> {
        if !self.ever || !bytes.starts_with(b"VC") {
            return Some((None, bytes));
        }
        let payload = bytes.get(10..)?;
        let id = u32::from_be_bytes(bytes[2..6].try_into().ok()?);
        if payload.len() > Self::MAX_PAYLOAD
            || bytes[7..10] != [1, 0, 0]
            || !self.active.contains(&id)
        {
            return None;
        }
        match bytes[6] {
            0x10 => Some((Some(id), payload)),
            0x20 => {
                self.active.remove(&id);
                None
            }
            _ => None,
        }
    }
}
#[test]
fn isolation() {
    let mut e = Events::default();
    let id = e
        .subscribe("a", Caller::Owner, &Value::Null, |e| {
            e.emit(&json!({"type":"changed"}));
            Value::Null
        })
        .unwrap();
    assert_eq!(e.next("a", &id).unwrap().0["type"], "ready");
    assert!(e.unsubscribe("b", &id, e.version).is_none());
    assert_eq!(e.next("a", &id).unwrap().0["type"], "changed");
    let mut views = Views::default();
    views.view("a", "w").select("t", "grid");
    assert!(views.view("b", "w").active.is_none());
}

#[test]
fn channel_wire() {
    let mut c = Channels::default();
    let id = 0x01020304;
    c.open(
        &json!(id),
        &BTreeSet::from(["rpc.binary-channels.v1".into()]),
    )
    .unwrap();
    let mut b = c.send(id, b"x", 0, false).unwrap();
    assert_eq!(b, [86, 67, 1, 2, 3, 4, 0x10, 1, 0, 0, b'x']);
    assert_eq!(c.route(b"raw"), Some((None, &b"raw"[..])));
    assert!(c.route(&b[..9]).is_none());
    for i in [5, 6, 7, 8, 9] {
        b[i] ^= 1;
        assert!(c.route(&b).is_none());
        b[i] ^= 1;
    }
    assert_eq!(c.route(&b), Some((Some(id), &b"x"[..])));
    b[6] = 0x20;
    assert!(c.route(&b[..10]).is_none());
    b[6] = 0x10;
    assert!(c.route(&b).is_none());
}
