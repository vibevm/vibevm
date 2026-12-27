#![deny(unsafe_code)]
use crate::error::WtResult;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Condvar, LazyLock, Mutex, Weak},
};
#[derive(Debug, Clone, Hash, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub host: String,
    pub id: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Sleep,
    Wake,
    Delete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    WorkspaceDeleted,
    AmbiguousOwner,
    AdmissionDenied,
}
#[derive(Default)]
struct State {
    next: u64,
    serving: u64,
    reopened: u64,
    deleted: bool,
}
#[derive(Default)]
struct Lane {
    state: Mutex<State>,
    ready: Condvar,
}
static LANES: LazyLock<Mutex<HashMap<Workspace, Weak<Lane>>>> = LazyLock::new(Default::default);
fn lane(key: &Workspace) -> Arc<Lane> {
    let mut lanes = LANES.lock().unwrap_or_else(|e| e.into_inner());
    lanes.retain(|_, l| l.strong_count() > 0);
    if let Some(l) = lanes.get(key).and_then(Weak::upgrade) {
        return l;
    }
    let l = Arc::new(Lane::default());
    lanes.insert(key.clone(), Arc::downgrade(&l));
    l
}
pub fn reopen(key: &Workspace) {
    lane(key)
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reopened += 1;
}
pub struct Permit {
    lane: Arc<Lane>,
    epoch: u64,
}
impl Permit {
    pub fn may_suspend(&self) -> bool {
        let s = self.lane.state.lock().unwrap_or_else(|e| e.into_inner());
        !s.deleted && s.reopened == self.epoch
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        let mut s = self.lane.state.lock().unwrap_or_else(|e| e.into_inner());
        s.serving += 1;
        self.lane.ready.notify_all();
    }
}
/// Reserve before starting any host or session I/O. Dropping the permit releases the next ticket.
pub fn enter(key: &Workspace, op: Operation, owners: usize) -> Result<Permit, Refusal> {
    if owners > 1 {
        return Err(Refusal::AmbiguousOwner);
    }
    let l = lane(key);
    let mut s = l.state.lock().unwrap_or_else(|e| e.into_inner());
    if s.deleted {
        return Err(Refusal::WorkspaceDeleted);
    }
    match op {
        Operation::Delete => s.deleted = true,
        Operation::Wake => s.reopened += 1,
        _ => {}
    }
    let epoch = s.reopened;
    let ticket = s.next;
    s.next += 1;
    while s.serving != ticket {
        s = l.ready.wait(s).unwrap_or_else(|e| e.into_inner());
    }
    let cancel = s.deleted && op != Operation::Delete;
    drop(s);
    let permit = Permit { lane: l, epoch };
    if cancel {
        Err(Refusal::WorkspaceDeleted)
    } else {
        Ok(permit)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pane {
    pub workspace: Workspace,
    pub pane: String,
    pub session: String,
}
pub fn sleeping(common: &Path, key: &Workspace) -> WtResult<Vec<Pane>> {
    Ok(crate::lifetime::read_store::<Pane>(common, "wake-panes")?
        .into_iter()
        .filter(|p| &p.workspace == key)
        .collect())
}
pub fn admit(
    common: &Path,
    panes: &[Pane],
    admission: impl Fn(&Pane) -> bool,
) -> WtResult<Result<(), Refusal>> {
    if !panes.iter().all(admission) {
        return Ok(Err(Refusal::AdmissionDenied));
    }
    crate::lifetime::update_store::<Pane, _>(common, "wake-panes", |saved| {
        for p in panes {
            saved.retain(|old| old.workspace != p.workspace || old.pane != p.pane);
            saved.push(p.clone())
        }
        (Ok(()), !panes.is_empty())
    })
}
pub fn retire(common: &Path, pane: &Pane) -> WtResult<bool> {
    crate::lifetime::update_store(common, "wake-panes", |saved: &mut Vec<Pane>| {
        let n = saved.len();
        saved.retain(|p| p != pane);
        let changed = saved.len() != n;
        (changed, changed)
    })
}
pub fn resume(
    common: &Path,
    key: &Workspace,
    mut wake: impl FnMut(&Pane) -> WtResult<()>,
) -> WtResult<()> {
    for p in sleeping(common, key)? {
        wake(&p)?;
        retire(common, &p)?;
    }
    Ok(())
}

pub fn local(path: &Path, op: Operation) -> WtResult<Permit> {
    let key = Workspace {
        host: "local".into(),
        id: crate::canonicalize_with_parents(path)
            .to_string_lossy()
            .into_owned(),
    };
    enter(&key, op, 1).map_err(|e| crate::WtError::InvalidInput {
        field: "workspace".into(),
        reason: format!("{e:?}"),
    })
}
