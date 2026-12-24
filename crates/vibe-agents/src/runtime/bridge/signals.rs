#![deny(unsafe_code)]
use super::*;
use crate::readiness::osc133_arbiter::*;
use crate::runtime::osc52::{Action as Response, Choice, Osc52Gate};
use vibe_mux::term::Event;
#[derive(Default)]
pub(super) struct Signals {
    gate: Option<Osc52Gate>,
    arbiter: Osc133Arbiter,
    last: Option<Instant>,
    serial: u64,
}
impl Signals {
    pub(super) fn human(&mut self, now: Instant) {
        self.last = Some(now)
    }
}
impl Bridge {
    pub(super) fn signal_rpc(&mut self, method: &str, p: &Value) -> Result<Value, Code> {
        let id = p["id"].as_str().ok_or("invalid_argument")?;
        let entry = self.live.get_mut(id).ok_or("pty_missing")?;
        let session = self.host.session(id).ok_or("pty_missing")?;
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
        let events: Vec<_> = session
            .screen()
            .lock()
            .map_err(|_| "vibe_daemon_offline")?
            .host_events()
            .collect();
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
        let mut write = None;
        for (at, alt, event) in events {
            match event {
                Event::Osc52(w) => write = Some((at, w)),
                Event::ShellMark(mark) => {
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
        let mut result = Response::Silent;
        let mut denied = false;
        let mut allowed = false;
        if let Some((at, w)) = write {
            signals.serial = signals.serial.wrapping_add(1);
            if let Some(last) = signals.last {
                gate.human_send(clock(last));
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
        let strip = gate.strip(
            clock(now),
            name,
            p["cols"].as_u64().unwrap_or(80).min(4096) as u16,
            p["en"] != true,
        );
        let mut reply = json!({"allowedProvider":allowed,"denied":denied,"serial":signals.serial,"strip":strip,"blocked":matches!(result,Response::BlockedNotice)});
        if let Response::Capture(a) = result {
            reply["text"] = json!(a.text);
            reply["primary"] = json!(a.primary);
        }
        Ok(reply)
    }
}
