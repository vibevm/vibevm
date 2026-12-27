#![deny(unsafe_code)]
use crate::ops_sleep::lifecycle::Workspace;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{LazyLock, Mutex},
};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    pub workspace: Workspace,
    pub path: PathBuf,
    pub branch: String,
    pub head: String,
    pub archived_ms: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InProgress,
    Deleted,
    Replacement,
    Unconfirmed,
    WrongHost,
    NotArchived,
    PendingRemoval,
    Host(String),
}
static LOCKS: LazyLock<Mutex<HashSet<Workspace>>> = LazyLock::new(Default::default);
struct Guard(Workspace);
impl Guard {
    fn acquire(key: &Workspace) -> Result<Self, Error> {
        if !LOCKS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone())
        {
            return Err(Error::InProgress);
        }
        Ok(Self(key.clone()))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        LOCKS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}
/// The owning host supplies its durable metadata transaction, launch seam and project fence.
pub trait Host {
    type Fence;
    fn tracked_here(&self, key: &Workspace) -> bool;
    fn record(&self, key: &Workspace) -> Result<Option<Record>, Error>;
    /// Patch only the archived record, never recreate a deleted workspace.
    fn mark(
        &self,
        key: &Workspace,
        value: Option<&Record>,
        activity_ms: Option<u64>,
    ) -> Result<(), Error>;
    fn archive_hooks(&self, r: &Record) -> Result<(), Error>;
    /// Apply normal safe removal with branch retention. Confirm vacancy against Git and disk.
    fn remove_preserving_branch(&self, r: &Record) -> Result<(), Error>;
    fn pending_removal(&self, r: &Record) -> bool;
    fn create_fence(&self, key: &Workspace) -> Result<Self::Fence, Error>;
    fn checkout_original(&self, r: &Record) -> Result<(), Error>;
    fn setup(&self, r: &Record) -> Result<(), Error>;
    fn invalidate_and_notify_created(&self, r: &Record);
}
pub fn archive(host: &impl Host, r: &Record) -> Result<(), Error> {
    let key = &r.workspace;
    let _guard = Guard::acquire(key)?;
    if !host.tracked_here(key) {
        return Err(Error::WrongHost);
    }
    let prior = host.record(key)?;
    host.archive_hooks(r)?;
    host.mark(key, Some(r), None)?;
    if let Err(err) = host.remove_preserving_branch(r) {
        host.mark(key, prior.as_ref(), None)?;
        return Err(err);
    }
    if host.record(key)?.as_ref() != Some(r) {
        return Err(Error::Deleted);
    }
    Ok(())
}
pub fn restore(
    host: &impl Host,
    key: &Workspace,
    now_ms: u64,
    setup: bool,
) -> Result<Record, Error> {
    let _guard = Guard::acquire(key)?;
    if !host.tracked_here(key) {
        return Err(Error::WrongHost);
    }
    let r = host.record(key)?.ok_or(Error::NotArchived)?;
    if r.workspace != *key {
        return Err(Error::WrongHost);
    }
    if host.pending_removal(&r) {
        return Err(Error::PendingRemoval);
    }
    let _fence = host.create_fence(key)?;
    if host.pending_removal(&r) {
        return Err(Error::PendingRemoval);
    }
    host.checkout_original(&r)?;
    host.mark(key, None, Some(now_ms))?;
    let result = if setup { host.setup(&r) } else { Ok(()) };
    host.invalidate_and_notify_created(&r);
    result?;
    Ok(r)
}

pub mod git_host;
