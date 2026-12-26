#![deny(unsafe_code)]
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Health {
    #[default]
    Unknown,
    Healthy,
    Degraded,
    Stalled,
    Paused,
}
#[derive(Default)]
pub struct Canary {
    health: Health,
    misses: u8,
    stalled: Option<Instant>,
    last: Option<Instant>,
    pending: Option<Instant>,
    next: Option<Instant>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Wait,
    Probe,
    Reset,
}
impl Canary {
    pub fn health(&self) -> Health {
        self.health
    }
    pub fn delivered(&mut self, now: Instant) {
        self.health = Health::Healthy;
        self.last = Some(now);
        self.misses = 0;
        self.stalled = None;
        self.pending = None
    }
    pub fn failed(&mut self) {
        self.health = Health::Unknown;
        self.pending = None;
        self.misses = 0;
        self.stalled = None
    }
    pub fn tick(&mut self, now: Instant, active: bool) -> Action {
        if !active {
            *self = Self::default();
            return Action::Wait;
        }
        if self.pending.is_some_and(|p| now >= p) {
            self.pending = None;
            self.misses = self.misses.saturating_add(1);
            if self.misses >= 2 {
                self.health = Health::Stalled;
                self.stalled.get_or_insert(now);
            } else {
                self.health = Health::Degraded
            }
        }
        if self
            .stalled
            .is_some_and(|s| now.saturating_duration_since(s) >= Duration::from_secs(900))
        {
            self.failed();
            self.next = Some(now + Duration::from_secs(15));
            return Action::Reset;
        }
        if self.next.is_some_and(|t| now < t) {
            return Action::Wait;
        }
        self.next = Some(now + Duration::from_secs(15));
        if self.health == Health::Healthy
            && self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(10))
        {
            return Action::Wait;
        }
        self.pending = Some(now + Duration::from_secs(5));
        Action::Probe
    }
}
#[derive(Default)]
pub struct Retry {
    failures: u32,
    next: Option<Instant>,
}
impl Retry {
    pub fn limited(&mut self, now: Instant) {
        self.next = Some(now + Duration::from_secs(2u64.pow(self.failures.min(6))));
        self.failures = self.failures.saturating_add(1)
    }
    pub fn due(&self, now: Instant) -> bool {
        self.next.is_some_and(|t| now >= t)
    }
    pub fn reconnect(&mut self, now: Instant) {
        if self.next.is_some() {
            self.next = Some(now)
        }
    }
    /// True means the recovered stream needs an immediate resync.
    pub fn recovered(&mut self) -> bool {
        let was = self.next.is_some();
        *self = Self::default();
        was
    }
}
#[derive(Default)]
pub struct CrashFuse {
    roots: BTreeSet<String>,
    after: Option<String>,
    next: Option<Instant>,
}
impl CrashFuse {
    pub fn register(&mut self, root: String) {
        self.roots.insert(root);
    }
    pub fn remove(&mut self, root: &str) {
        self.roots.remove(root);
    }
    pub fn tick(&mut self, now: Instant, attached: bool) -> Vec<String> {
        if !attached || self.roots.is_empty() {
            self.next = None;
            return vec![];
        }
        if self.next.is_some_and(|t| now < t) {
            return vec![];
        }
        self.next = Some(now + Duration::from_secs(10));
        let mut roots: Vec<_> = self
            .roots
            .iter()
            .filter(|r| self.after.as_ref().is_none_or(|a| *r > a))
            .take(8)
            .cloned()
            .collect();
        if roots.is_empty() {
            roots.extend(self.roots.iter().take(8).cloned())
        }
        self.after = roots.last().cloned();
        roots
    }
}
