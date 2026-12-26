#![deny(unsafe_code)]
//! Read-only inventory and admission. No stop, signal or removal capability.
use serde::Serialize;
use sha2::{Digest, Sha256};
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    LaunchHook,
    Service,
    HookScript,
    HostRecord,
    TerminalDaemon,
    IsolatedHome,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum Status {
    Present,
    Removed,
    KeptShared,
    NeedsAction,
    Error,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    pub status: Status,
    pub detail: String,
}
impl Entry {
    pub fn ledger(
        kind: Kind,
        name: String,
        recorded: &[u8],
        current: Option<&[u8]>,
        shared: bool,
    ) -> Self {
        let (status, detail) = match current {
            None => (Status::Removed, "absent"),
            Some(_) if shared => (Status::KeptShared, "another build uses this"),
            Some(bytes) if bytes == recorded => (Status::Present, "matches ledger"),
            _ => (Status::NeedsAction, "modified; keep"),
        };
        Self {
            kind,
            name,
            status,
            detail: detail.into(),
        }
    }
}
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VerifiedTarget {
    pub pid: u32,
    pub start: u64,
    pub executable: String,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Preview {
    steps: Vec<Entry>,
    homes: Vec<Entry>,
    targets: Vec<VerifiedTarget>,
}
#[derive(PartialEq, Debug)]
pub enum Refusal {
    Running(Vec<String>),
    BlanketYes,
    Reconfirm,
    Unverified,
    Timeout,
    Busy,
}
pub enum Approval<'a> {
    Tty(bool),
    Apply(&'a str),
    BlanketYes,
}
impl Preview {
    /// Inputs come from the owned artifact inventory, never a repository walk.
    pub fn observe(owned: Vec<Entry>, targets: Result<Vec<VerifiedTarget>, ()>) -> Self {
        let (mut homes, mut steps): (Vec<_>, Vec<_>) = owned
            .into_iter()
            .filter(|e| e.kind != Kind::TerminalDaemon)
            .partition(|e| e.kind == Kind::IsolatedHome);
        for kind in [
            Kind::LaunchHook,
            Kind::Service,
            Kind::HookScript,
            Kind::HostRecord,
        ] {
            if !steps.iter().any(|e| e.kind == kind) {
                steps.push(Entry {
                    kind,
                    name: String::new(),
                    status: Status::Removed,
                    detail: "absent".into(),
                })
            }
        }
        let verified = targets.as_ref().is_ok_and(|v| {
            v.iter()
                .all(|t| t.pid > 0 && t.start > 0 && !t.executable.is_empty())
        });
        let mut targets = targets.unwrap_or_default();
        targets.sort();
        let (status, detail) = if !verified {
            (Status::NeedsAction, "verify and stop manually")
        } else if targets.is_empty() {
            (Status::Removed, "absent")
        } else {
            (Status::Present, "verified")
        };
        steps.push(Entry {
            kind: Kind::TerminalDaemon,
            name: "terminal daemon".into(),
            status,
            detail: detail.into(),
        });
        steps.sort_by(|a, b| (&a.kind, &a.name).cmp(&(&b.kind, &b.name)));
        homes.sort_by(|a, b| a.name.cmp(&b.name));
        Self {
            steps,
            homes,
            targets,
        }
    }
    pub fn hash(&self) -> Result<String, serde_json::Error> {
        Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(self)?)))
    }
    pub fn begin<'a>(
        &'a self,
        active: &[String],
        approval: Approval<'_>,
        fences: &'a mut Fences,
    ) -> Result<Drain<'a>, Refusal> {
        if !active.is_empty() {
            return Err(Refusal::Running(active.to_vec()));
        }
        match approval {
            Approval::BlanketYes => return Err(Refusal::BlanketYes),
            Approval::Tty(true) => {}
            Approval::Apply(hash) if self.hash().is_ok_and(|v| v == hash) => {}
            _ => return Err(Refusal::Reconfirm),
        }
        if self
            .steps
            .iter()
            .any(|e| e.kind == Kind::TerminalDaemon && e.status == Status::NeedsAction)
        {
            return Err(Refusal::Unverified);
        }
        if fences.blocked {
            return Err(Refusal::Busy);
        }
        fences.blocked = true;
        Ok(Drain {
            fences,
            approved: self,
        })
    }
}
#[derive(Default)]
pub struct Fences {
    blocked: bool,
}
impl Fences {
    pub fn launches_and_daemon_allowed(&self) -> bool {
        !self.blocked
    }
}
pub struct Drain<'a> {
    fences: &'a mut Fences,
    approved: &'a Preview,
}
impl Drop for Drain<'_> {
    fn drop(&mut self) {
        self.fences.blocked = false
    }
}
impl Drain<'_> {
    pub fn validate(
        &self,
        cancel_and_drain: impl FnOnce(u64) -> bool,
        reprobe: impl FnOnce() -> (Preview, Vec<String>),
    ) -> Result<(), Refusal> {
        if !cancel_and_drain(10000) {
            return Err(Refusal::Timeout);
        }
        let (fresh, active) = reprobe();
        if !active.is_empty() {
            return Err(Refusal::Running(active));
        }
        if self.approved != &fresh {
            return Err(Refusal::Reconfirm);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview() {
        let e = Entry::ledger(Kind::LaunchHook, "hook".into(), b"a", Some(b"b"), false);
        assert_eq!(e.status, Status::NeedsAction);
        let p = Preview::observe(vec![e], Err(()));
        assert_eq!(p.steps.len(), 5);
        let mut f = Fences::default();
        assert!(matches!(
            p.begin(&[], Approval::Tty(true), &mut f),
            Err(Refusal::Unverified)
        ));
        assert!(f.launches_and_daemon_allowed())
    }
    #[test]
    fn drain() {
        let p = Preview::observe(vec![], Ok(vec![]));
        let mut f = Fences::default();
        assert!(matches!(
            p.begin(&["shell".into()], Approval::Tty(true), &mut f),
            Err(Refusal::Running(_))
        ));
        let d = p
            .begin(&[], Approval::Apply(&p.hash().unwrap()), &mut f)
            .unwrap();
        assert_eq!(d.validate(|_| false, || panic!()), Err(Refusal::Timeout));
        assert_eq!(
            d.validate(
                |ms| ms == 10000,
                || (Preview::observe(vec![], Err(())), vec![])
            ),
            Err(Refusal::Reconfirm)
        );
        drop(d);
        assert!(f.launches_and_daemon_allowed())
    }
}
