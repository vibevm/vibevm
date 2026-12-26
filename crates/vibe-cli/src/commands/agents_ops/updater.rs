#![deny(unsafe_code)]
use super::{Mode, ROSTER};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
// Only stable, exact three-component releases are admitted unattended.
fn version(s: &str) -> Option<[u64; 3]> {
    let mut parts = s.split('.');
    let mut out = [0; 3];
    for v in &mut out {
        let part = parts.next()?;
        if part.len() > 1 && part.starts_with('0') || !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *v = part.parse().ok()?
    }
    parts.next().is_none().then_some(out)
}
#[derive(Debug, PartialEq)]
pub enum Warning {
    Reachable,
    ChannelLagged,
}
pub fn warning(agent: &str, installed: &str, latest: &str, minimum: &str) -> Option<Warning> {
    if !ROSTER.contains(&agent) || version(installed)? >= version(minimum)? {
        return None;
    }
    Some(if version(latest)? >= version(minimum)? {
        Warning::Reachable
    } else {
        Warning::ChannelLagged
    })
}
pub struct Admission<'a> {
    pub mode: Mode,
    pub enabled: bool,
    pub managed_and_used: bool,
    pub custom_command: bool,
    pub fresh: bool,
    pub installed: &'a str,
    pub native_verified: bool,
    pub launcher_and_target_owned: bool,
    pub permissions: [u32; 2],
    pub environment: &'a [&'a str],
    pub policy_blocked: bool,
    pub pin: [u8; 32],
    pub bytes: &'a [u8],
}
impl Admission<'_> {
    fn allows(&self, target: &str) -> bool {
        self.mode == Mode::Auto
            && self.enabled
            && self.managed_and_used
            && !self.custom_command
            && self.fresh
            && self.native_verified
            && self.launcher_and_target_owned
            && self.permissions.iter().all(|mode| mode & 0o222 == 0o200)
            && !self.environment.iter().any(|k| {
                matches!(
                    *k,
                    "DISABLE_AUTOUPDATER"
                        | "DISABLE_UPDATES"
                        | "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
                )
            })
            && !self.policy_blocked
            && version(target)
                .zip(version(self.installed))
                .is_some_and(|(new, old)| new > old)
            && !self.bytes.is_empty()
            && Sha256::digest(self.bytes)[..] == self.pin
    }
}
#[derive(Serialize, Deserialize, PartialEq, Clone, Debug)]
pub struct Request {
    pub id: String,
    pub agent: String,
    pub target: String,
    pub retry: Option<String>,
}
#[derive(Serialize, Deserialize, PartialEq, Clone, Copy, Debug)]
pub enum State {
    Pending,
    Failed,
    Succeeded,
}
#[derive(Serialize, Deserialize)]
struct Receipt {
    request: Request,
    state: State,
}
/// Persist the snapshot under the host writer lock before dispatching a new attempt.
#[derive(Default, Serialize, Deserialize)]
pub struct Ledger {
    failed: BTreeMap<String, u64>,
    receipts: VecDeque<Receipt>,
}
#[derive(Debug, PartialEq)]
pub enum Decision {
    Run,
    Replay(State),
    Conflict,
    Denied,
    Cooldown,
    Busy,
}
impl Ledger {
    /// Replace the host snapshot only after the whole new ledger reaches disk.
    pub fn persist(&self, path: &std::path::Path) -> std::io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| std::io::Error::other("missing ledger parent"))?;
        let mut stage = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(stage.as_file_mut(), self)?;
        stage.as_file().sync_all()?;
        stage.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    pub fn reserve(&mut self, req: Request, gate: &Admission<'_>, now: u64) -> Decision {
        if let Some(old) = self.receipts.iter().find(|r| r.request.id == req.id) {
            return if old.request == req {
                Decision::Replay(old.state)
            } else {
                Decision::Conflict
            };
        }
        if req.id.trim().is_empty()
            || !ROSTER.contains(&req.agent.as_str())
            || !gate.allows(&req.target)
        {
            return Decision::Denied;
        }
        if self
            .receipts
            .iter()
            .any(|r| r.request.agent == req.agent && r.state == State::Pending)
        {
            return Decision::Busy;
        }
        if let Some(id) = &req.retry {
            if !self.receipts.iter().any(|r| {
                r.request.id == *id
                    && r.state == State::Failed
                    && r.request.agent == req.agent
                    && r.request.target == req.target
            }) || self
                .receipts
                .iter()
                .any(|r| r.request.retry.as_ref() == Some(id))
            {
                return Decision::Conflict;
            }
        } else if self
            .failed
            .get(&req.agent)
            .is_some_and(|t| now.saturating_sub(*t) < 86400000)
        {
            return Decision::Cooldown;
        }
        if self.receipts.len() >= 128 {
            let Some(i) = self.receipts.iter().position(|r| r.state != State::Pending) else {
                return Decision::Busy;
            };
            self.receipts.remove(i);
        }
        self.receipts.push_back(Receipt {
            request: req,
            state: State::Pending,
        });
        Decision::Run
    }
    pub fn finish(&mut self, id: &str, observed: &str, now: u64) -> Option<State> {
        let r = self
            .receipts
            .iter_mut()
            .find(|r| r.request.id == id && r.state == State::Pending)?;
        if version(observed)
            .zip(version(&r.request.target))
            .is_some_and(|(actual, target)| actual >= target)
        {
            r.state = State::Succeeded;
            self.failed.remove(&r.request.agent);
        } else {
            r.state = State::Failed;
            self.failed.insert(r.request.agent.clone(), now);
        }
        Some(r.state)
    }
    pub fn restore(snapshot: &[u8], now: u64) -> Result<Self, &'static str> {
        let mut ledger: Self = serde_json::from_slice(snapshot).map_err(|_| "invalid ledger")?;
        if ledger.receipts.len() > 128
            || ledger.failed.len() > 64
            || ledger.failed.keys().any(|k| !ROSTER.contains(&k.as_str()))
        {
            return Err("invalid ledger");
        }
        for r in &mut ledger.receipts {
            if !ROSTER.contains(&r.request.agent.as_str()) {
                return Err("unknown agent");
            }
            if r.state == State::Pending {
                r.state = State::Failed;
                ledger.failed.insert(r.request.agent.clone(), now);
            }
        }
        Ok(ledger)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn gate() -> Admission<'static> {
        Admission {
            mode: Mode::Auto,
            enabled: true,
            managed_and_used: true,
            custom_command: false,
            fresh: true,
            installed: "1.0.0",
            native_verified: true,
            launcher_and_target_owned: true,
            permissions: [0o755; 2],
            environment: &[],
            policy_blocked: false,
            pin: Sha256::digest(b"bin").into(),
            bytes: b"bin",
        }
    }
    fn req(id: &str) -> Request {
        Request {
            id: id.into(),
            agent: "pi".into(),
            target: "2.0.0".into(),
            retry: None,
        }
    }
    #[test]
    fn opt_out() {
        let mut g = gate();
        assert!(g.allows("2.0.0"));
        assert!(!g.allows("2.0.0-beta"));
        g.permissions[1] = 0o777;
        assert!(!g.allows("2.0.0"));
        g = gate();
        g.environment = &["DISABLE_UPDATES"];
        assert!(!g.allows("2.0.0"));
        g = gate();
        g.pin = [0; 32];
        assert!(!g.allows("2.0.0"))
    }
    #[test]
    fn replay() {
        let mut l = Ledger::default();
        assert_eq!(l.reserve(req("x"), &gate(), 0), Decision::Run);
        assert_eq!(
            l.reserve(req("x"), &gate(), 0),
            Decision::Replay(State::Pending)
        );
        let mut l = Ledger::restore(&serde_json::to_vec(&l).unwrap(), 1).unwrap();
        assert_eq!(l.reserve(req("y"), &gate(), 1), Decision::Cooldown);
        let mut y = req("y");
        y.retry = Some("x".into());
        assert_eq!(l.reserve(y, &gate(), 2), Decision::Run);
        assert_eq!(l.finish("y", "1.9.9", 3), Some(State::Failed));
        assert_eq!(l.reserve(req("y"), &gate(), 4), Decision::Conflict)
    }
    #[test]
    fn channels() {
        assert_eq!(
            warning("pi", "1.0.0", "1.9.0", "1.10.0"),
            Some(Warning::ChannelLagged)
        );
        assert_eq!(
            warning("pi", "1.0.0", "2.0.0", "1.10.0"),
            Some(Warning::Reachable)
        )
    }
}
