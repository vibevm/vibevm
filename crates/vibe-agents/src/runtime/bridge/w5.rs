#![deny(unsafe_code)]
use super::*;
use crate::{
    accounts::rotation::{LiveChat, Sweep},
    backends::{registry, third_party::Adapter},
    sessions::{
        history::{self, Metrics},
        journal::{Error, Event, Journal},
        session::{Command, Decision, Kind, Lease, Session as Saved},
    },
    state_api::w5::{Accounts, text},
};
use std::path::PathBuf;
const WRITER: &str = "bridge:w5";
struct Attached {
    lease: Lease,
    provider: String,
    home: String,
    chat: bool,
    turning: bool,
    pane: Option<String>,
}
pub(super) struct State {
    dir: PathBuf,
    journal: Journal,
    attached: BTreeMap<String, Attached>,
    accounts: Accounts,
    sweeps: BTreeMap<String, Sweep>,
    registry: registry::Cache,
    _guard: std::fs::File,
}
fn code(e: Error) -> Code {
    match e {
        Error::Stale => "stale_writer",
        Error::Conflict => "operation_conflict",
        Error::NotAttached => "not_attached",
        Error::Invalid => "invalid_argument",
        Error::Unreadable => "unreadable_journal",
        _ => "journal_unavailable",
    }
}
impl State {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let guard = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("sessions.writer"))?;
        guard.try_lock().map_err(io::Error::other)?;
        let journal = Journal::open(&dir.join("sessions.db")).map_err(io::Error::other)?;
        if !journal.read_only {
            journal.recover_writer(WRITER).map_err(io::Error::other)?;
        }
        Ok(Self {
            dir: dir.into(),
            accounts: Accounts::load(dir)?,
            sweeps: BTreeMap::new(),
            journal,
            attached: BTreeMap::new(),
            registry: Default::default(),
            _guard: guard,
        })
    }
    pub(super) fn claude_home(&self) -> Result<Option<PathBuf>, Code> {
        self.accounts
            .home(&self.dir, self.accounts.active("claude"))
    }
    fn codex_target<'a>(&'a self, prefs: &'a Value) -> &'a str {
        if self.accounts.pools.contains_key("codex") {
            self.accounts.active("codex")
        } else {
            prefs["accounts"]["active_codex"]
                .as_str()
                .unwrap_or("system")
        }
    }
    pub(super) fn codex_home(
        &self,
        prefs: &Value,
        env: &mut BTreeMap<String, String>,
    ) -> Result<(), Code> {
        let id = self.codex_target(prefs);
        crate::accounts::codex_home::apply(&self.dir, id, env)?;
        if id != "system" {
            crate::accounts::placement::Placement::launch_history(&env["CODEX_HOME"])?;
        }
        Ok(())
    }
    fn track(&mut self, s: &Saved, l: Lease) {
        self.attached.insert(
            l.id.clone(),
            Attached {
                lease: l,
                provider: s.provider.clone(),
                home: self.accounts.active(&s.provider).into(),
                chat: s.kind == Kind::Chat,
                turning: false,
                pane: None,
            },
        );
    }
    fn release_idle(&mut self, provider: &str, message: &str, now: i64) -> Vec<String> {
        let reg = &self.accounts.pools[provider];
        let mut released = vec![];
        self.attached.retain(|id, a| {
            if a.provider != provider || !a.chat || a.home == reg.active().id {
                return true;
            }
            let chat = LiveChat {
                home: &a.home,
                live: true,
                turning: a.turning,
                background: a.pane.is_some(),
                wake_pending: false,
            };
            let op = format!("switch:{}:{}", reg.revision(), a.lease.fence);
            let _ = self.journal.apply(
                Command {
                    lease: &a.lease,
                    op: &op,
                    timestamp_ms: now,
                    event: Event::Preview(message.into()),
                },
                &AtomicBool::new(false),
                |_| false,
            );
            if chat.release(reg, reg.revision(), None) && self.journal.release(&a.lease).is_ok() {
                released.push(id.clone());
                return false;
            }
            true
        });
        released
    }
    fn rotate(&mut self, p: &Value, now: u64) -> Result<Value, Code> {
        let mut v = self.accounts.call(&self.dir, "accounts.rotate", p, now)?;
        let released = self.release_idle(
            text(p, "provider")?,
            v["card"]["message"].as_str().unwrap_or_default(),
            now as i64,
        );
        v["released"] = json!(released);
        Ok(v)
    }
    fn health(&mut self, provider: Option<&str>, now: u64, ru: bool) -> Result<(), Code> {
        let settings = crate::catalog::settings::global();
        let prefs = &settings["accounts"];
        // Refresh rotation policy without replaying an initial active-account
        // selection over a successful automatic switch on every status read.
        let policy = json!({"automatic_switching":prefs["automatic_switching"],"paused_accounts":prefs["paused_accounts"],"provider_order":prefs["provider_order"]});
        let mut pending = Vec::new();
        for (name, reg) in &mut self.accounts.pools {
            if provider.is_some_and(|id| id != name) {
                continue;
            }
            reg.configure(&policy, now);
            let Some(item) = reg.sweep_item(now) else {
                continue;
            };
            // A status request for one provider must not throttle other pools.
            let sweep = self.sweeps.entry(name.clone()).or_default();
            if let Some(cuts) = sweep.due(now, [item]).remove(name) {
                pending.extend(cuts.into_iter().map(|cut| (name.clone(), cut)));
            }
        }
        for (name, cut) in pending {
            let params = json!({"provider":name,"source":cut.source,"observed_ms":cut.observed_ms,"reset_ms":cut.reset_ms,"verified_subscription":cut.verified_subscription,"ru":ru});
            if let Err(e) = self.rotate(&params, now) {
                if let Some(sweep) = self.sweeps.get_mut(&name) {
                    sweep.failed(&name, now);
                }
                if e != "rotation_unavailable" {
                    return Err(e);
                }
            }
        }
        Ok(())
    }
    fn call(&mut self, r: &Request, now: u64) -> Result<Value, Code> {
        let p = &r.params;
        let method = r.method.as_str();
        let ms = now as i64;
        match method {
            "accounts.reset_grant" if p["provider"] == "codex" => {
                let prefs = crate::catalog::settings::global();
                let target = self.codex_target(&prefs);
                self.codex_home(&prefs, &mut BTreeMap::new())?;
                crate::accounts::reset_ledger::grant(&self.dir, target, &prefs["accounts"], p)
            }
            "chat.plan" => {
                let root = Path::new(text(p, "workspace")?);
                if !root.is_absolute() || !root.is_dir() {
                    return Err("invalid_argument");
                }
                let prefs = crate::chat::preferences::Chat::for_workspace(root);
                Ok(prefs.plan(
                    text(p, "provider")?,
                    p["prompt"].as_str().unwrap_or_default(),
                    p["native_suggestion"].as_str(),
                ))
            }
            "sessions.create" | "chat.create" => {
                let kind = match method {
                    "chat.create" => Kind::default(),
                    _ if p["kind"] == "in_terminal" => Kind::Terminal,
                    _ if p["kind"] == "in_chat" => Kind::Chat,
                    _ => return Err("invalid_argument"),
                };
                let s = Saved {
                    provider: text(p, "provider")?.into(),
                    workspace: text(p, "workspace")?.into(),
                    host: "local".into(),
                    kind,
                    handles: if p.get("handle").is_some() {
                        vec![text(p, "handle")?.into()]
                    } else {
                        vec![]
                    },
                    staged: None,
                };
                let (s, l) = if method == "chat.create" {
                    let root = Path::new(&s.workspace);
                    if !root.is_absolute() || !root.is_dir() {
                        return Err("invalid_argument");
                    }
                    let chat = crate::chat::preferences::Chat::for_workspace(root);
                    let l = chat
                        .create(&self.journal, s, WRITER, None, false)
                        .map_err(code)?;
                    (self.journal.inspect(&l.id).map_err(code)?, l)
                } else {
                    let l = self.journal.create(&s, WRITER, None, false).map_err(code)?;
                    (s, l)
                };
                let surface = if s.kind == Kind::Chat {
                    "in_chat"
                } else {
                    "in_terminal"
                };
                let reply = json!({"id":l.id,"fence":l.fence,"kind":surface});
                self.track(&s, l);
                Ok(reply)
            }
            "sessions.append" | "chat.after_reset" | "chat.maintenance" => {
                let id = text(p, "id")?;
                let a = self.attached.get_mut(id).ok_or("not_attached")?;
                if p["fence"].as_i64() != Some(a.lease.fence) {
                    return Err("stale_writer");
                }
                let event: Event = if method == "sessions.append" {
                    serde_json::from_value(p["event"].clone()).map_err(|_| "invalid_argument")?
                } else {
                    use crate::sessions::journal::{Block, Prompt};
                    if !a.chat {
                        return Err("invalid_argument");
                    }
                    let saved = self.journal.inspect(id).map_err(code)?;
                    let prefs =
                        crate::chat::preferences::Chat::for_workspace(Path::new(&saved.workspace));
                    if method == "chat.after_reset" {
                        let mut resume = false;
                        prefs.after_reset(|| resume = true);
                        if !resume {
                            return Ok(json!({"action":"none"}));
                        }
                        Event::Send {
                            prompt: Prompt {
                                role: "user".into(),
                                blocks: vec![Block::Text {
                                    text: "Continue".into(),
                                }],
                                skills: None,
                            },
                            target: None,
                        }
                    } else {
                        let number = |v: &Value| {
                            v.as_u64()
                                .and_then(|n| usize::try_from(n).ok())
                                .ok_or("invalid_argument")
                        };
                        let idle = p.get("idle_minutes").map(number).transpose()?;
                        let (mut stop, mut compact) = (false, false);
                        prefs.maintenance(
                            &a.provider,
                            idle,
                            number(&p["tokens"])?,
                            || stop = true,
                            || compact = true,
                        );
                        if stop {
                            if a.turning || a.pane.is_some() {
                                return Err("busy");
                            }
                            self.journal.release(&a.lease).map_err(code)?;
                            self.attached.remove(id);
                            return Ok(json!({"action":"detached"}));
                        }
                        if !compact {
                            return Ok(json!({"action":"none"}));
                        }
                        Event::Compact(text(p, "summary")?.into())
                    }
                };
                if serde_json::to_vec(&event).map_err(|_| "encoding")?.len() > 256 * 1024 {
                    return Err("invalid_argument");
                }
                let mut m: Metrics =
                    serde_json::from_value(p.get("metrics").cloned().unwrap_or(json!({})))
                        .map_err(|_| "invalid_argument")?;
                m.provider = a.provider.clone();
                m.account = a.home.clone();
                let turning = match &event {
                    Event::Send { .. } => true,
                    Event::Output(_) => false,
                    _ => a.turning,
                };
                let cmd = Command {
                    lease: &a.lease,
                    op: text(p, "op")?,
                    timestamp_ms: p["timestamp_ms"].as_i64().ok_or("invalid_argument")?,
                    event,
                };
                let receipt = self
                    .journal
                    .apply_measured(
                        cmd,
                        &AtomicBool::new(false),
                        |target| target == a.provider,
                        Some(m),
                    )
                    .map_err(code)?;
                let Decision::Accepted(seq) = receipt.result else {
                    return Err("invalid_argument");
                };
                if !receipt.replayed {
                    a.turning = turning;
                }
                Ok(json!({"seq":seq,"replayed":receipt.replayed}))
            }
            "sessions.resume" => {
                let id = text(p, "id")?;
                let s = self.journal.inspect(id).map_err(code)?;
                let detached = !self.attached.contains_key(id);
                if detached {
                    let l = self.journal.attach(id, WRITER).map_err(code)?;
                    self.track(&s, l);
                }
                let a = &self.attached[id];
                Ok(
                    json!({"id":id,"fence":a.lease.fence,"detached":detached,"session":s,"pane":a.pane}),
                )
            }
            "sessions.list" | "sessions.search" => {
                let full = method == "sessions.search";
                let query = if full { text(p, "query")? } else { "" };
                let mut rows =
                    history::native(&self.dir.join("sessions.db"), ms, full).map_err(code)?;
                rows.retain(|e| e.matches(query, full));
                Ok(json!({"sessions":rows}))
            }
            "sessions.journal" => {
                let id = text(p, "id")?;
                self.journal.inspect(id).map_err(code)?;
                let after = p["after"].as_i64().unwrap_or(0);
                if after < 0 {
                    return Err("invalid_argument");
                }
                let limit = p["limit"].as_u64().unwrap_or(32).clamp(1, 128) as usize;
                let mut page = self.journal.replay(id, after, limit + 1).map_err(code)?;
                let mut bytes = 0;
                let mut keep = 0;
                for event in page.events.iter().take(limit) {
                    bytes += serde_json::to_vec(event).map_err(|_| "encoding")?.len();
                    if bytes > 512 * 1024 && keep > 0 {
                        break;
                    }
                    keep += 1;
                }
                let more = page.events.len() > keep;
                page.events.truncate(keep);
                page.boundary = after + keep as i64;
                let mut v = json!(page);
                v["more"] = more.into();
                Ok(v)
            }
            "sessions.spend_summary" => {
                let (month, week, _) = self.journal.totals(ms).map_err(code)?;
                Ok(json!({"month":month,"week":week}))
            }
            "accounts.list" => {
                self.accounts.call(&self.dir, method, p, now)?;
                self.health(p["provider"].as_str(), now, p["ru"] == true)?;
                self.accounts.call(&self.dir, method, p, now)
            }
            "accounts.usage" => {
                let provider = text(p, "provider")?;
                self.health(Some(provider), now, p["ru"] == true)?;
                let (_, _, mut ledger) = self.journal.totals(ms).map_err(code)?;
                if let Some(reg) = self.accounts.pools.get(provider) {
                    for a in reg.accounts() {
                        ledger.record(provider, &a.id, now, Default::default(), a.windows.clone())
                    }
                }
                Ok(
                    json!({"provider":ledger.provider(provider),"accounts":ledger.accounts(provider)}),
                )
            }
            "backends.acp_status" => Ok(
                json!({"protocolVersion":1,"platform":registry::target(),"attached_chats":self.attached.values().filter(|a|a.chat).count()}),
            ),
            "backends.registry_lookup" => {
                let plans = self
                    .registry
                    .lookup(now, |_| {
                        let data = if let Some(doc) = p.get("catalog") {
                            serde_json::to_vec(doc)?
                        } else {
                            std::fs::read(self.dir.join("acp-registry.json"))?
                        };
                        Ok((200, data))
                    })
                    .map_err(|_| "catalog_unavailable")?;
                let results:Vec<_>=plans.iter().filter(|i|p["agent"].as_str().is_none_or(|id|id==i.agent)).map(|i|json!({"agent":i.agent,"platform":i.platform,"archive":i.archive,"sha256":i.sha256,"version":i.version,"hash":i.hash()})).collect();
                Ok(json!({"plans":results}))
            }
            "backends.third_party_specs" => {
                let a = Adapter::qwen(vec![], (1, 0, 120), (1, 0, 120));
                Ok(
                    json!({"qwen":{"args":a.args,"modes":a.modes,"deletes_sessions":a.deletes_sessions}}),
                )
            }
            "accounts.rotate" => self.rotate(p, now),
            _ => self.accounts.call(&self.dir, method, p, now),
        }
    }
}
impl Drop for State {
    fn drop(&mut self) {
        for a in self.attached.values() {
            let _ = self.journal.release(&a.lease);
        }
    }
}
impl Bridge {
    pub(super) fn w5_call(&mut self, r: &Request) -> Result<Value, Code> {
        let now = self.now_ms();
        let state = self.w5.as_mut().ok_or("state_unavailable")?;
        let mut v = state.call(r, now)?;
        if r.method == "sessions.resume" && r.params["launch"] == true {
            let id = text(&r.params, "id")?;
            if !v["pane"]
                .as_str()
                .is_some_and(|pane| self.live.contains_key(pane))
            {
                let launched = (|| {
                    let s = &v["session"];
                    let handle = s["handles"]
                        .as_array()
                        .and_then(|a| a.last())
                        .and_then(Value::as_str)
                        .filter(|h| {
                            !h.starts_with('-')
                                && !h.is_empty()
                                && h.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"-_:./".contains(&b))
                        })
                        .ok_or("missing_provider_handle")?;
                    let args = match text(s, "provider")? {
                        "claude" | "hermes" | "qwen" => vec!["--resume", handle],
                        "codex" => vec!["resume", handle],
                        "opencode" => vec!["--session", handle],
                        _ => return Err("unsupported_resume"),
                    };
                    let spec = json!({"cwd":s["workspace"],"provider":s["provider"],"args":args});
                    self.launch(&spec)
                })();
                let row = match launched {
                    Ok(row) => row,
                    Err(error) => {
                        if v["detached"] == true
                            && let Some(state) = self.w5.as_mut()
                            && let Some(a) = state.attached.get(id)
                        {
                            state.journal.release(&a.lease).map_err(code)?;
                            state.attached.remove(id);
                        }
                        return Err(error);
                    }
                };
                let pane = text(&row, "id")?;
                self.w5.as_mut().unwrap().attached.get_mut(id).unwrap().pane = Some(pane.into());
                v["pane"] = json!(pane);
            }
        }
        Ok(v)
    }
}

#[test]
fn codex_grant_survives_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let call = |key: &str, n: u32| {
        let mut state = State::open(tmp.path()).unwrap();
        let req=serde_json::from_value(json!({"id":"a","authToken":"owner","method":"accounts.reset_grant","params":{"provider":"codex","confirmed":true,"remaining":n,"idempotency_key":key}})).unwrap();
        state.call(&req, 0).unwrap()
    };
    let first = call("first", 1);
    assert_eq!(first["decision"], "spend");
    assert_eq!(call("first", 0), first);
    assert_eq!(call("second", 1)["decision"], "denied");
}
