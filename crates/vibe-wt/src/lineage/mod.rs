#![deny(unsafe_code)]
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub installation: String,
    pub host: String,
    pub workspace: String,
    pub instance: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    AmbiguousParent,
    HostConflict,
    Cycle,
    Retired,
    Changed,
}
pub fn infer(
    explicit: Option<Option<Key>>,
    terminal: Option<Key>,
    task: Option<Key>,
    cwd: &[Key],
) -> Result<Option<Key>, Error> {
    if let Some(v) = explicit {
        return Ok(v);
    }
    if let Some(v) = terminal.or(task) {
        return Ok(Some(v));
    }
    match cwd {
        [] => Ok(None),
        [v] => Ok(Some(v.clone())),
        _ => Err(Error::AmbiguousParent),
    }
}
#[derive(Default)]
pub struct Graph {
    revision: u64,
    parents: BTreeMap<Key, Key>,
    retired: BTreeSet<Key>,
}
pub enum Domain {
    Lineage,
    Profile,
    Other,
}
impl Graph {
    pub fn saved(&mut self, domain: Domain) {
        if !matches!(domain, Domain::Other) {
            self.revision = self.revision.wrapping_add(1);
        }
    }
    pub fn query(&self, prior: Option<u64>) -> (u64, Option<&BTreeMap<Key, Key>>) {
        (
            self.revision,
            (prior != Some(self.revision)).then_some(&self.parents),
        )
    }
    pub fn retire(&mut self, key: Key) {
        self.parents.remove(&key);
        self.parents.retain(|_, p| p != &key);
        self.retired.insert(key);
        self.saved(Domain::Lineage)
    }
    pub fn reparent(
        &mut self,
        child: Key,
        parent: Option<Key>,
        expected: Option<Option<&Key>>,
    ) -> Result<(), Error> {
        if expected.is_some_and(|p| self.parents.get(&child) != p) {
            return Err(Error::Changed);
        }
        if self.retired.contains(&child) {
            return Err(Error::Retired);
        }
        if let Some(p) = parent {
            if p.host != child.host {
                return Err(Error::HostConflict);
            }
            if self.retired.contains(&p) {
                return Err(Error::Retired);
            }
            let mut cursor = Some(&p);
            let mut visited = BTreeSet::new();
            while let Some(k) = cursor {
                if k == &child || !visited.insert(k) {
                    return Err(Error::Cycle);
                }
                cursor = self.parents.get(k);
            }
            self.parents.insert(child, p);
        } else {
            self.parents.remove(&child);
        }
        self.saved(Domain::Lineage);
        Ok(())
    }
}
pub struct Store {
    pub installation: String,
    pub removed: bool,
    pub revoked: bool,
    pub forwarded_removed: bool,
    pub rows: Vec<Key>,
}
pub fn resolve<'a>(stores: &'a [Store], child: &Key, parent: &Key) -> Option<&'a Key> {
    let find = |k: &Key| {
        let mut stores = stores.iter().filter(|s| {
            !s.removed
                && !s.revoked
                && !s.forwarded_removed
                && !s.installation.is_empty()
                && s.installation == k.installation
        });
        let store = stores.next()?;
        if stores.next().is_some() {
            return None;
        }
        let mut rows = store.rows.iter().filter(|r| *r == k);
        let row = rows.next()?;
        rows.next().is_none().then_some(row)
    };
    find(child)?;
    if child == parent {
        return None;
    }
    find(parent)
}
