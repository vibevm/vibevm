#![deny(unsafe_code)]
//! Host-side policy; no shell execution, portable preferences or network polling.
pub mod companion;
pub mod runtime;
pub mod uninstall;
pub mod updater;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
pub const ROSTER: [&str; 7] = ["claude", "codex", "opencode", "qwen", "hermes", "pi", "agy"];
#[derive(Debug, PartialEq)]
pub enum Launch {
    User,
    Managed,
    Offer,
    Unknown,
}
#[derive(Default)]
pub struct Registry {
    managed: BTreeSet<String>,
    used: BTreeSet<String>,
}
impl Registry {
    pub fn launch(&mut self, id: &str, on_path: bool) -> Launch {
        if !ROSTER.contains(&id) {
            Launch::Unknown
        } else if on_path {
            Launch::User
        } else if self.managed.contains(id) {
            self.used.insert(id.into());
            Launch::Managed
        } else {
            Launch::Offer
        }
    }
    pub fn install(
        &mut self,
        id: &str,
        accepted: bool,
        bytes: &[u8],
        pin: Option<[u8; 32]>,
        confirm_unpinned: bool,
        installer: impl FnOnce(&str, &[u8]) -> bool,
    ) -> bool {
        if !accepted
            || !ROSTER.contains(&id)
            || bytes.is_empty()
            || !pin.map_or(confirm_unpinned, |p| Sha256::digest(bytes)[..] == p)
            || !installer(id, bytes)
        {
            return false;
        }
        self.managed.insert(id.into());
        true
    }
    pub fn used(&self, id: &str) -> bool {
        self.used.contains(id)
    }
}
#[derive(Default, PartialEq, Debug, Clone, Copy)]
pub enum Mode {
    Off,
    #[default]
    Remind,
    Auto,
}
impl Mode {
    pub fn consent(answer: &str, managed: bool) -> Result<Self, &'static str> {
        match answer {
            "auto" if managed => Ok(Self::Auto),
            "remind" => Ok(Self::Remind),
            _ => Err("invalid update consent"),
        }
    }
}
#[derive(Default)]
pub struct Scheduler {
    checks: BTreeMap<String, bool>,
    queued: Vec<(bool, String)>,
    active: BTreeSet<String>,
}
impl Scheduler {
    pub fn probe(&mut self, id: &str) -> bool {
        if self.checks.contains_key(id) {
            return false;
        }
        self.checks.insert(id.into(), false);
        true
    }
    /// True means discard the stale result and run another probe for all waiters.
    pub fn reprobe(&mut self, id: &str) -> bool {
        if self.checks.remove(id) == Some(true) {
            self.probe(id)
        } else {
            false
        }
    }
    pub fn enqueue(&mut self, id: &str, manual: bool) {
        if self.active.contains(id) {
            return;
        }
        if let Some(row) = self.queued.iter_mut().find(|r| r.1 == id) {
            row.0 |= manual
        } else {
            self.queued.push((manual, id.into()))
        }
    }
    pub fn start(&mut self, slots: usize) -> Option<String> {
        if self.active.len() >= slots || self.queued.is_empty() {
            return None;
        }
        let i = self.queued.iter().position(|r| r.0).unwrap_or(0);
        let id = self.queued.remove(i).1;
        self.active.insert(id.clone());
        Some(id)
    }
    pub fn complete(&mut self, id: &str) {
        if self.active.remove(id)
            && let Some(v) = self.checks.get_mut(id)
        {
            *v = true
        }
    }
}
/// Only return policy key names, never a package-manager config dump.
pub fn release_age(
    error: &str,
    mut configured: impl FnMut(&str, u64) -> bool,
) -> Vec<&'static str> {
    let error = error.to_lowercase();
    if !error.contains("notarget") || !error.contains("with a date before") {
        return vec![];
    }
    ["min-release-age", "before"]
        .into_iter()
        .filter(|k| configured(k, 5000))
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback() {
        let mut r = Registry::default();
        assert!(!r.install("pi", false, b"x", None, true, |_, _| panic!()));
        assert!(!r.install("pi", true, b"x", Some([0; 32]), true, |_, _| panic!()));
        assert!(r.install("pi", true, b"x", None, true, |_, _| true));
        assert_eq!(r.launch("pi", true), Launch::User);
        assert!(!r.used("pi"));
        assert_eq!(r.launch("pi", false), Launch::Managed);
        assert!(r.used("pi"));
        assert!(Mode::consent("auto", false).is_err())
    }
    #[test]
    fn promotion() {
        let mut s = Scheduler::default();
        assert!(s.probe("pi"));
        assert!(!s.probe("pi"));
        s.enqueue("agy", false);
        s.enqueue("pi", false);
        s.enqueue("pi", true);
        assert_eq!(s.start(1).as_deref(), Some("pi"));
        assert_eq!(s.start(1), None);
        s.complete("pi");
        assert!(s.reprobe("pi"));
        assert!(!s.reprobe("pi"));
        assert_eq!(s.queued.len(), 1)
    }
    #[test]
    fn policies() {
        assert_eq!(
            release_age("notarget x with a date before y", |key, ms| ms == 5000
                && key == "before"),
            ["before"]
        )
    }
}
