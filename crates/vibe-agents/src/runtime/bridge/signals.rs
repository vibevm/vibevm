#![deny(unsafe_code)]
use super::*;
use crate::readiness::osc133_arbiter::*;
use crate::runtime::osc52::{Action as Response, Choice, Osc52Gate};
use vibe_mux::term::Event;
#[derive(Default)]
pub(super) struct Signals {
    pub(super) exit: Exit,
    records: crate::osc7501::Records,
    write: Option<(Instant, vibe_mux::term::Osc52Write)>,
    gate: Option<Osc52Gate>,
    arbiter: Osc133Arbiter,
    last: Option<Instant>,
    serial: u64,
    pocket_offloaded: Option<String>,
}
impl Signals {
    pub(super) fn human(&mut self, now: Instant) {
        self.last = Some(now)
    }
    pub(super) fn take_pocket_offloaded(&mut self) -> Option<String> {
        self.pocket_offloaded.take()
    }
}
impl Bridge {
    pub fn power_preferences(settings: &Value) -> Power {
        let mut power = Power::default();
        power.mode = match settings["keep_awake"].as_str() {
            Some("auto") => Mode::WhileWorking,
            Some("on") => Mode::Always,
            _ => Mode::Off,
        };
        power.prevent_display_sleep = settings["keep_display_on"] == true;
        power
    }
    pub(super) fn drain_signals(&mut self, tick: bool) {
        let mut settled = Vec::new();
        for (id, entry) in &mut self.live {
            let Some(session) = self.host.session(id) else {
                continue;
            };
            let screen = session.screen();
            let Ok(mut t) = screen.lock() else { continue };
            let mut events: Vec<_> = t
                .events()
                .map(|event| (Instant::now(), false, event))
                .collect();
            events.extend(t.host_events());
            drop(t);
            let agent = id.as_str().into();
            let signals = &mut entry.signals;
            let mut frames = vec![];

            for (at, alt, event) in events {
                match event {
                    Event::Osc52(w) => signals.write = Some((at, w)),
                    Event::Bell => {
                        entry.row["bellSerial"] = json!(
                            entry.row["bellSerial"]
                                .as_u64()
                                .unwrap_or_default()
                                .wrapping_add(1)
                        );
                        if let Some(service) = &self.service {
                            service.bell(&agent);
                        }
                    }
                    Event::CustomOsc { code: 7501, body } => {
                        let parsed = crate::osc7501::parse(&body);
                        if parsed
                            .iter()
                            .any(|f| matches!(f, crate::osc7501::Frame::Prompt))
                        {
                            settled.push(id.clone());
                        }
                        frames.extend(parsed);
                    }
                    Event::ShellMark(mark) => {
                        if mark == vibe_mux::term::ShellMark::Prompt {
                            frames.push(crate::osc7501::Frame::Prompt);
                            settled.push(id.clone());
                        }
                        let pane = Pane {
                            pty: id,
                            incarnation: 1,
                            alt_screen: alt,
                            needs_probe: true,
                        };
                        let mut decision = signals.arbiter.observe(pane, 1, Lane::Authority, mark);
                        if let Decision::Check(probe) = decision {
                            let fg = match session.foreground() {
                                Ok(None) if entry.row["kind"] == "shell" => Foreground::Shell,
                                Ok(Some(_)) => Foreground::Program,
                                _ => Foreground::Unknown,
                            };
                            decision = signals.arbiter.resolve(pane, probe, fg);
                        }
                        if let Decision::Commit(code) = decision {
                            entry.row["lastExit"] = json!(code);
                        }
                    }
                    _ => (),
                }
            }
            if entry.row["kind"] == "agent"
                && (!frames.is_empty() || tick && !signals.records.is_empty())
                && let Some(service) = &self.service
            {
                let _ = service.update(|engine, now| {
                    for frame in frames {
                        signals
                            .records
                            .apply(frame, now, engine, &agent, &entry.token);
                    }
                    if tick {
                        signals.records.tick(now, engine, &agent, &entry.token);
                    }
                });
            }
        }
        for id in settled {
            self.clear_turn_stop(&id);
        }
    }
    pub(super) fn signal_rpc(&mut self, method: &str, p: &Value) -> Result<Value, Code> {
        let id = p["id"].as_str().ok_or("invalid_argument")?;
        if let Some(root) = self.receipts.clone() {
            self.configure_transfer_store(&root)
                .map_err(|_| "storage")?;
        }
        let live_title = self
            .host
            .session(id)
            .and_then(|s| s.screen().lock().ok().map(|t| t.title().trim().to_owned()))
            .filter(|s| !s.is_empty());
        let host_label = self.rpc.source_id.clone().or_else(|| Some("local".into()));
        let entry = self.live.get_mut(id).ok_or("pty_missing")?;

        use crate::runtime::osc52::Policy;
        self.consent.policy = match p["policy"].as_u64() {
            Some(1) => Policy::Allow,
            Some(2) => Policy::Deny,
            _ => Policy::Ask,
        };
        let signals = &mut entry.signals;
        let gate = signals.gate.get_or_insert_with(|| {
            Osc52Gate::new(
                id,
                entry.row["cwd"].as_str().unwrap_or_default(),
                entry.row["provider"].as_str().unwrap_or_default(),
                cfg!(target_os = "linux"),
            )
        });
        let now = Instant::now();
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let epoch = *START.get_or_init(|| now);
        let clock = |at: Instant| {
            if at >= epoch {
                86400000 + at.duration_since(epoch).as_millis() as u64
            } else {
                86400000u64.saturating_sub(epoch.duration_since(at).as_millis() as u64)
            }
        };
        let write = signals.write.take();
        let mut result = Response::Silent;
        let mut denied = false;
        let mut allowed = false;
        let mut personal = false;
        if let Some((at, w)) = write {
            signals.serial = signals.serial.wrapping_add(1);
            if let Some(last) = signals.last {
                let last_ms = clock(last);
                gate.human_send(last_ms);
                personal = clock(at)
                    .checked_sub(last_ms)
                    .is_some_and(|age| age <= 1000);
            }
            if now.duration_since(at).as_secs() < 60 {
                result = gate.tick(clock(at), Some(&mut self.consent), [w]);
            }
        } else if method == "pty.osc52.decide" && p["serial"].as_u64() == Some(signals.serial) {
            let choice = match p["choice"].as_str() {
                Some("yes") => Choice::Enter,
                Some("no") => Choice::Escape,
                Some("always") => Choice::Always,
                Some("never") => Choice::Never,
                _ => return Err("invalid_argument"),
            };
            result = gate.choose(clock(now), p["focused"] == true, &mut self.consent, choice);
            allowed = matches!(choice, Choice::Always) && matches!(result, Response::Capture(_));
            if allowed {
                self.consent.providers.remove(&(
                    entry.row["cwd"].as_str().unwrap_or_default().into(),
                    entry.row["provider"].as_str().unwrap_or_default().into(),
                ));
            }
            denied = matches!(choice, Choice::Never) && self.consent.policy == Policy::Deny;
        }
        let name = entry.row["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        let terminal_title = live_title
            .or_else(|| {
                entry.row["name"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .or_else(|| {
                entry.row["provider"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| id.to_owned());
        let strip = gate.strip(
            clock(now),
            name,
            p["cols"].as_u64().unwrap_or(80).min(4096) as u16,
            p["en"] != true,
        );
        let mut reply = json!({"allowedProvider":allowed,"denied":denied,"serial":signals.serial,"strip":strip,"blocked":matches!(result,Response::BlockedNotice)});
        if let Response::Capture(a) = result {
            let origin = if personal {
                "osc52-personal"
            } else {
                "osc52-spontaneous"
            };
            if a.text.len() > 65_536 {
                let captured_at_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                let provenance = crate::transfer::Provenance {
                    source_kind: crate::transfer::SourceKind::Output,
                    agent_id: Some(id.to_owned()),
                    host: host_label,
                    terminal_title: Some(terminal_title),
                    url: Some(origin.to_owned()),
                    captured_at_ms,
                    ..Default::default()
                };
                let entry_id = self
                    .transfers
                    .pocket
                    .capture_with_id(crate::transfer::Fragment::output(&a.text, None, provenance))
                    .map_err(|_| "capture_failed")?
                    .ok_or("capture_failed")?;
                reply["entry_id"] = json!(entry_id);
                signals.pocket_offloaded = Some(entry_id);
                reply["pocket"] = json!(true);
                reply["pocketRoute"] = json!("file");
                reply["pocketOrigin"] = json!(origin);
                return Ok(reply);
            }
            reply["text"] = json!(a.text);
            reply["primary"] = json!(a.primary);
            reply["pocketOrigin"] = json!(origin);
        }
        Ok(reply)
    }
}

pub(super) type Exit = std::sync::Arc<std::sync::OnceLock<Option<i32>>>;
impl Signals {
    pub(super) fn exit_code(&self) -> Option<i32> {
        self.exit.get().copied().flatten()
    }
}
pub(super) trait ExitProbe: Session {
    fn harvest_exit_code(&mut self) -> Option<i32>;
}
#[cfg(unix)]
impl ExitProbe for crate::daemon::unix::Pty {
    fn harvest_exit_code(&mut self) -> Option<i32> {
        self.wait().ok().and_then(|s| s.code())
    }
}
#[cfg(windows)]
impl ExitProbe for crate::daemon::windows::Pty {
    fn harvest_exit_code(&mut self) -> Option<i32> {
        self.try_wait().ok().flatten().map(|code| code as i32)
    }
}
pub(super) struct Tracked<S>(pub(super) S, pub(super) Exit);
impl<S: ExitProbe> Session for Tracked<S> {
    fn exited(&mut self) -> io::Result<bool> {
        if !self.0.exited()? {
            return Ok(false);
        }
        let _ = self.1.set(self.0.harvest_exit_code());
        Ok(true)
    }
    fn foreground(&self) -> io::Result<Option<String>> {
        self.0.foreground()
    }
    fn echo_enabled(&self) -> io::Result<Option<bool>> {
        self.0.echo_enabled()
    }
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.write(data)
    }
    fn resize(&mut self, c: u16, r: u16) -> io::Result<()> {
        self.0.resize(c, r)
    }
    fn screen(&self) -> std::sync::Arc<std::sync::Mutex<crate::term::Terminal>> {
        self.0.screen()
    }
}

#[test]
#[cfg(unix)]
fn awake_requires_working_agent() {
    use crate::runtime::lifecycle::Assertion;
    struct Lease;
    impl Assertion for Lease {
        fn held(&mut self) -> bool {
            true
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(tmp.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    let row = b
        .launch(&json!({"provider":"shell","cwd":tmp.path()}))
        .unwrap();
    let id = row["id"].as_str().unwrap();
    b.power.mode = Mode::WhileWorking;
    b.awake
        .reconcile(&b.power, b.working(), |_| panic!())
        .unwrap();
    let entry = b.live.get_mut(id).unwrap();
    entry.row["kind"] = json!("agent");
    b.service
        .as_ref()
        .unwrap()
        .update(|e, t| {
            e.register(
                crate::PaneOwner {
                    id: id.into(),
                    workspace: crate::WorkspaceRef {
                        host: "local".into(),
                        worktree_id: "test".into(),
                    },
                    provider: Some(crate::Tier1Agent::Claude),
                    pid: None,
                    session_id: None,
                    launch_token: entry.token.clone(),
                    structured: false,
                    local: true,
                },
                t,
            )
        })
        .unwrap();
    b.host
        .session(id)
        .unwrap()
        .screen()
        .lock()
        .unwrap()
        .feed(b"\x1b]7501;state=working\x07");
    b.drain_signals(false);
    b.awake
        .reconcile(&b.power, b.working(), |_| Ok(Box::new(Lease)))
        .unwrap();
    assert!(b.awake.badge(true).is_some());
}
