#![deny(unsafe_code)]
use super::{
    Session,
    admission::{Admission, Intent, Limit, Refusal},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[derive(Clone, Copy)]
pub struct MuxProfile {
    pub exit_summary: fn(usize) -> Option<String>,
    pub declined: &'static str,
    pub notice: fn(String) -> String,
    pub error: fn(&str) -> String,
}
impl Default for MuxProfile {
    fn default() -> Self {
        Self {
            exit_summary: |n| (n > 0).then(|| n.to_string()),
            declined: "handover_declined",
            notice: std::convert::identity,
            error: str::to_owned,
        }
    }
}
pub struct DaemonConfig {
    pub idle_timeout: Duration,
    pub build_version: String,
    pub build_hash: String,
    pub profile: MuxProfile,
}
impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            idle_timeout: Duration::from_secs(120),
            build_version: env!("CARGO_PKG_VERSION").into(),
            build_hash: option_env!("GIT_HASH").unwrap_or_default().into(),
            profile: Default::default(),
        }
    }
}
struct Entry {
    meta: super::SessionMeta,
    session: Box<dyn Session>,
    intent: Intent,
    owned: bool,
}
pub struct Daemon {
    pub service_identity: String,
    pub config: DaemonConfig,
    born: Instant,
    adopted: bool,
    clients: HashSet<String>,
    sessions: HashMap<String, Entry>,
    retired: bool,
    pub held_calls: usize,
    pub relays: usize,
    pub admission: Admission,
    pub notices: VecDeque<String>,
}
#[derive(Debug)]
pub enum LaunchError {
    Refused(Refusal),
    Io(io::Error),
    Retired,
}
#[derive(Default)]
pub struct Eligibility {
    pub committed: bool,
    pub detached: bool,
    pub separate_scope: bool,
    pub spawns_in_flight: bool,
    pub transferring: bool,
}
impl Daemon {
    pub fn new(now: Instant, limit: Limit) -> Self {
        Self::configured(now, limit, DaemonConfig::default())
    }
    pub fn configured(now: Instant, limit: Limit, config: DaemonConfig) -> Self {
        Self {
            service_identity: crate::nonce().expect("daemon identity requires entropy"),
            config,
            born: now,
            adopted: false,
            clients: HashSet::new(),
            sessions: HashMap::new(),
            retired: false,
            held_calls: 0,
            relays: 0,
            admission: Admission::new(limit, now),
            notices: VecDeque::new(),
        }
    }
    pub fn connect(&mut self, id: String) -> bool {
        if self.retired {
            return false;
        }
        self.adopted = true;
        self.clients.insert(id);
        true
    }
    pub fn disconnect(&mut self, id: &str) -> Option<String> {
        self.clients.remove(id);
        (self.config.profile.exit_summary)(self.sessions.values().filter(|e| e.owned).count())
    }
    pub fn idle(&self, now: Instant) -> bool {
        self.sessions.is_empty()
            && self.relays == 0
            && self.held_calls == 0
            && self.clients.is_empty()
            && (self.adopted
                || self.retired
                || now.saturating_duration_since(self.born) >= self.config.idle_timeout)
    }
    pub fn reap(&mut self) {
        self.sessions
            .retain(|_, e| !matches!(e.session.exited(), Ok(true)))
    }
    pub fn meta_mut(&mut self, id: &str) -> Option<&mut super::SessionMeta> {
        self.sessions.get_mut(id).map(|e| &mut e.meta)
    }
    pub fn check_attach(
        &self,
        target: &str,
        parent_id: &str,
        pane: &str,
    ) -> Result<(), &'static str> {
        if parent_id != self.service_identity {
            return Ok(());
        }
        let mut current = Some(pane);
        for _ in 0..=self.sessions.len() + 1 {
            let Some(id) = current else { return Ok(()) };
            if id == target {
                return Err("cyclic_attach");
            }
            current = self
                .sessions
                .get(id)
                .and_then(|e| e.meta.parent_id.as_deref());
        }
        Err("cyclic_attach")
    }
    pub fn session_with_meta(
        &mut self,
        id: &str,
    ) -> Option<(&mut (dyn Session + 'static), &mut super::SessionMeta)> {
        self.sessions
            .get_mut(id)
            .map(|e| (e.session.as_mut(), &mut e.meta))
    }
    pub fn session(&mut self, id: &str) -> Option<&mut (dyn Session + 'static)> {
        self.sessions.get_mut(id).map(|e| e.session.as_mut())
    }
    pub fn attach_or_spawn(
        &mut self,
        id: &str,
        intent: Intent,
        owned: bool,
        spawn: impl FnOnce() -> io::Result<Box<dyn Session>>,
    ) -> Result<bool, LaunchError> {
        if self.retired {
            return Err(LaunchError::Retired);
        }
        if self.sessions.contains_key(id) {
            return Ok(false);
        }
        let automatic = self
            .sessions
            .values()
            .filter(|e| e.intent.automatic())
            .count();
        self.admission
            .charge(Instant::now(), intent, self.sessions.len(), automatic, 0)
            .map_err(LaunchError::Refused)?;
        let session = spawn().map_err(LaunchError::Io)?;
        self.sessions.insert(
            id.to_string(),
            Entry {
                meta: Default::default(),
                session,
                intent,
                owned,
            },
        );
        Ok(true)
    }
    pub fn close(&mut self, id: &str, confirmed: bool) -> Result<(), String> {
        let Some(entry) = self.sessions.get(id) else {
            return Ok(());
        };
        if !confirmed {
            if entry.owned {
                return Err((self.config.profile.error)("agent_owned"));
            }
            if let Some(name) = entry.session.foreground().map_err(|_| "unverifiable")? {
                return Err(super::shell::teardown(&name));
            }
        }
        self.sessions.remove(id);
        Ok(())
    }
    fn notice(&mut self, text: String) {
        if self.notices.len() >= 256 {
            self.notices.pop_front();
        }
        self.notices.push_back((self.config.profile.notice)(text))
    }
    pub fn pause(&mut self, reason: &str) {
        let msg = self.admission.pause(reason);
        self.notice(msg)
    }
    pub fn sample(&mut self, now: Instant, count: u64) {
        if self.admission.pressure.sample(now, count) && self.admission.paused().is_none() {
            self.pause("pressure")
        }
    }
    /// Both controllers must be exclusively borrowed. No session leaves the incumbent before publication succeeds.
    pub fn handover(
        &mut self,
        next: &mut Self,
        gate: Eligibility,
        publish: impl FnOnce() -> io::Result<()>,
    ) -> Result<usize, &'static str> {
        if !gate.committed
            || !gate.detached
            || cfg!(target_os = "linux") && !gate.separate_scope
            || gate.spawns_in_flight
            || gate.transferring
            || self.retired
            || next.retired
            || !next.sessions.is_empty()
            || !next.clients.is_empty()
            || next.relays != 0
            || next.held_calls != 0
            || publish().is_err()
        {
            self.notice(self.config.profile.declined.into());
            return Err(self.config.profile.declined);
        }
        next.service_identity.clone_from(&self.service_identity);
        next.sessions = std::mem::take(&mut self.sessions);
        std::mem::swap(&mut self.admission, &mut next.admission);
        self.retired = true;
        self.clients.clear();
        next.born = Instant::now();
        next.adopted = false;
        Ok(next.sessions.len())
    }
}
#[derive(Default)]
pub struct Background {
    failures: u32,
    retry_at: Option<Instant>,
    pub notice: Option<String>,
}
impl Background {
    pub fn retry(&mut self) {
        *self = Self::default()
    }
    /// Run from the background service, not the terminal read loop. No child output is accumulated in the host.
    pub fn run(&mut self, mut cmd: Command) -> io::Result<()> {
        if self.failures >= 3 || self.retry_at.is_some_and(|t| Instant::now() < t) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let result = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if result.as_ref().is_ok_and(|s| s.success()) {
            self.retry();
            return Ok(());
        }
        self.failures += 1;
        let seconds = 2u64.pow(self.failures - 1);
        self.retry_at = Some(Instant::now() + Duration::from_secs(seconds));
        self.notice = Some(if self.failures >= 3 {
            "Фоновая задача на паузе · Повторить".into()
        } else {
            format!("Сбой фоновой задачи · повтор через {seconds} с")
        });
        Err(result
            .err()
            .unwrap_or_else(|| io::Error::other("background process failed")))
    }
}
#[cfg(all(test, unix))]
#[test]
fn transfer() {
    use crate::daemon::unix::Pty;
    let now = Instant::now();
    let limit = Limit::resolve(None).unwrap();
    let mut old = Daemon::new(now, limit);
    let mut new = Daemon::new(now, limit);
    assert!(old.idle(now + Duration::from_secs(120)));
    old.connect("ui".into());
    old.attach_or_spawn("a", Intent::Interactive, true, || {
        Ok(Box::new(Pty::spawn(Command::new("/bin/cat"), 80, 24, 100)?))
    })
    .unwrap();
    let screen = old.session("a").unwrap().screen();
    assert_eq!(old.disconnect("ui"), Some(1.to_string()));
    assert!(!old.idle(now));
    assert_eq!(
        old.handover(&mut new, Eligibility::default(), || panic!()),
        Err("handover_declined")
    );
    let eligible = || Eligibility {
        committed: true,
        detached: true,
        separate_scope: true,
        ..Default::default()
    };
    assert!(
        old.handover(&mut new, eligible(), || Err(io::ErrorKind::TimedOut.into()))
            .is_err()
    );
    assert!(old.session("a").is_some());
    assert_eq!(old.handover(&mut new, eligible(), || Ok(())), Ok(1));
    assert!(old.idle(now));
    assert!(std::sync::Arc::ptr_eq(
        &screen,
        &new.session("a").unwrap().screen()
    ));
    new.session("a").unwrap().write(b"hello\n").unwrap();
    let start = Instant::now();
    while !screen.lock().unwrap().grid().clean_copy().contains("hello") {
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::yield_now()
    }
    assert!(new.close("a", false).is_err());
    new.close("a", true).unwrap()
}

#[test]
fn cyclic_attach() {
    let d = Daemon::new(Instant::now(), Limit::resolve(None).unwrap());
    assert_eq!(
        d.check_attach("a", &d.service_identity, "a"),
        Err("cyclic_attach")
    );
    assert!(d.check_attach("b", &d.service_identity, "a").is_ok());
    assert!(d.check_attach("a", "other", "a").is_ok());
}
