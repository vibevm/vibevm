#![deny(unsafe_code)]
use super::store::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Partition {
    User,
    Ssh(String),
    Runtime(String),
    TeamHomes,
}
impl Partition {
    fn key(&self) -> Result<String> {
        match self {
            Self::User => Ok("local".into()),
            Self::Ssh(id) => Ok(format!("ssh:{id}")),
            Self::Runtime(id) => Ok(format!("runtime:{id}")),
            Self::TeamHomes => Err(Error::Denied("reserved partition")),
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Overlay {
    pub drafts: Map<String, String>,
    pub pages: Map<String, serde_json::Value>,
}
impl Overlay {
    pub fn draft(&mut self, workspace: &str, path: &str, text: Option<String>) {
        let key = format!("{workspace}\0{path}");
        if let Some(v) = text {
            self.drafts.insert(key, v);
        } else {
            self.drafts.remove(&key);
        }
    }
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pane {
    pub pty: Option<String>,
    pub incarnation: Option<String>,
    pub generation: u64,
    pub grid: Option<(u16, u16)>,
    pub records: Map<String, serde_json::Value>,
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub pinned: bool,
    pub group: String,
    pub panes: Map<String, Pane>,
    pub order: Vec<String>,
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub tabs: Map<String, Tab>,
    closed: Set<String>,
    fences: Map<String, u64>,
    pub revision: u64,
    relays: Map<String, String>,
    owned: Map<String, String>,
}
impl Workspace {
    pub fn relay(&mut self, tab: &str, value: Option<String>) {
        self.owned.remove(tab);
        if let Some(v) = value {
            self.relays.insert(tab.into(), v);
        } else {
            self.relays.remove(tab);
        }
    }
    pub fn reconcile(&mut self, mut delta: Map<String, Option<String>>, complete: bool) -> bool {
        if complete {
            for k in self.owned.keys() {
                delta.entry(k.clone()).or_default();
            }
        }
        let mut refused = false;
        for (k, v) in delta {
            let current = self.relays.get(&k);
            if current != self.owned.get(&k) && current != v.as_ref()
                || v.is_some() && !self.tabs.contains_key(&k)
            {
                refused = true;
                continue;
            }
            self.relay(&k, v.clone());
            if let Some(id) = v {
                self.owned.insert(k, id);
            }
        }
        refused
    }
    fn remove(&mut self, t: &str, l: &str, time: u64) -> Result<Pane> {
        let tab = self
            .tabs
            .get_mut(t)
            .ok_or(Error::Denied("lease_not_owned"))?;
        if tab.pinned {
            return Err(Error::Denied("pty_tab_locked"));
        }
        let pane = tab
            .panes
            .remove(l)
            .ok_or(Error::Denied("lease_not_owned"))?;
        tab.order.retain(|v| v != l);
        if tab.panes.is_empty() {
            self.tabs.remove(t);
            self.closed.insert(t.into());
        }
        self.relay(t, None);
        self.fences
            .insert(format!("{t}:{l}"), time.saturating_add(300000));
        Ok(pane)
    }
}
#[derive(Default, Clone)]
pub struct Topology {
    hosts: Map<String, Map<String, Workspace>>,
    revision: u64,
}
pub enum Edit<'a> {
    Admit(&'a str),
    Withdraw,
    Close,
    Grid(u16, u16),
    Move {
        to: &'a str,
        pty: Option<&'a str>,
        new_tab: bool,
        keep_source: bool,
    },
    Bind {
        generation: u64,
        pty: &'a str,
        incarnation: &'a str,
    },
}
impl Topology {
    pub fn load(s: &Snapshot) -> Result<Self> {
        let mut hosts: Map<String, Map<String, Workspace>> = s
            .sections
            .get("ws_sessions_by_host")
            .map(|v| serde_json::from_str(v))
            .transpose()?
            .unwrap_or_default();
        if hosts.contains_key("shared:homes") {
            return Err(Error::Denied("reserved partition"));
        }
        if let Some(local) = s.sections.get("ws_session") {
            hosts.insert("local".into(), serde_json::from_str(local)?);
        }
        Ok(Self {
            hosts,
            revision: s.revision,
        })
    }
    pub fn get(&self, host: &Partition, workspace: &str) -> Option<&Workspace> {
        self.hosts.get(&host.key().ok()?)?.get(workspace)
    }
    pub fn hosts(&self) -> impl Iterator<Item = &str> {
        self.hosts.keys().map(String::as_str)
    }
    pub fn apply(
        &mut self,
        db: &mut Profile,
        host: &Partition,
        workspace: &str,
        tab: &str,
        leaf: &str,
        op: Edit<'_>,
        time: u64,
    ) -> Result<&'static str> {
        let h = host.key()?;
        if [tab, leaf]
            .iter()
            .any(|id| id.is_empty() || id.contains(':'))
        {
            return Err(Error::Denied("invalid_argument"));
        }
        let mut next = self.clone();
        let key = format!("{tab}:{leaf}");
        let mut owners = vec![];
        for (id, m) in &self.hosts {
            if let Some(w) = m.get(workspace) {
                if w.closed.contains(tab) {
                    return Err(Error::Denied("tab_already_closed"));
                }
                if let Edit::Move { to, new_tab, .. } = op {
                    if to.is_empty() || to.contains(':') || to == tab {
                        return Err(Error::Denied("invalid_argument"));
                    }
                    if w.closed.contains(to) {
                        return Err(Error::Denied("tab_already_closed"));
                    }
                    if new_tab && w.tabs.contains_key(to) {
                        return Err(Error::Denied("destination_tab_occupied"));
                    }
                }
                for (t, row) in &w.tabs {
                    if row.panes.contains_key(leaf) {
                        if t != tab {
                            return Err(Error::Denied("slot_on_different_tab"));
                        }
                        owners.push(id.clone())
                    }
                }
            }
        }
        if !matches!(op, Edit::Move { .. }) {
            owners = vec![h]
        }
        if owners.is_empty() {
            return Err(Error::Denied("lease_not_owned"));
        }
        let mut status = "committed";
        let mut held = None;
        for id in owners {
            let w = next
                .hosts
                .entry(id)
                .or_default()
                .entry(workspace.into())
                .or_default();
            let old = w.clone();
            let generation = w.revision + 1;
            match op {
                Edit::Admit(group) => {
                    let t = w.tabs.entry(tab.into()).or_default();
                    if t.panes.contains_key(leaf) {
                        return Ok("exists");
                    }
                    t.group = group.into();
                    t.order.push(leaf.into());
                    t.panes.insert(
                        leaf.into(),
                        Pane {
                            generation,
                            ..Default::default()
                        },
                    );
                    w.fences.remove(&key);
                    status = "admitted"
                }
                Edit::Close | Edit::Withdraw => {
                    w.remove(tab, leaf, time)?;
                }
                Edit::Grid(c, r) => {
                    w.tabs
                        .get_mut(tab)
                        .and_then(|t| t.panes.get_mut(leaf))
                        .ok_or(Error::Denied("lease_not_owned"))?
                        .grid = Some((c, r))
                }
                Edit::Bind {
                    generation: expected,
                    pty,
                    incarnation,
                } => {
                    if w.fences.get(&key).is_some_and(|until| time < *until) {
                        return Err(Error::Denied("pane_closed"));
                    }
                    let p = w
                        .tabs
                        .get_mut(tab)
                        .and_then(|t| t.panes.get_mut(leaf))
                        .ok_or(Error::Denied("lease_not_owned"))?;
                    if p.generation != expected {
                        return Err(Error::Denied("pty_binding_mismatch"));
                    }
                    p.pty = Some(pty.into());
                    p.incarnation = Some(incarnation.into());
                    p.generation = generation;
                }
                Edit::Move {
                    to,
                    pty,
                    keep_source,
                    ..
                } => {
                    if keep_source && w.tabs[tab].panes.len() == 1 {
                        return Err(Error::Denied("sole_slot"));
                    }
                    let mut p = w.remove(tab, leaf, time)?;
                    if p.pty.as_deref() != pty {
                        return Err(Error::Denied("pty_binding_mismatch"));
                    }
                    if held.as_ref().is_some_and(|v| v != &p.incarnation) {
                        return Err(Error::Denied("stage_layout_changed"));
                    }
                    held = Some(p.incarnation.clone());
                    p.generation = generation;
                    let dest = w.tabs.entry(to.into()).or_default();
                    dest.order.push(leaf.into());
                    dest.panes.insert(leaf.into(), p);
                    w.relay(to, None);
                }
            }
            if *w != old {
                w.revision = generation;
            }
        }
        if self.hosts == next.hosts {
            return Ok("exists");
        }
        let mut changes = Changes::new();
        let mut remote = next.hosts.clone();
        if let Some(local) = remote.remove("local")
            && self.hosts.get("local") != Some(&local)
        {
            changes.insert("ws_session".into(), Some(serde_json::to_string(&local)?));
        }
        if !remote.is_empty() {
            changes.insert(
                "ws_sessions_by_host".into(),
                Some(serde_json::to_string(&remote)?),
            );
        }
        next.revision = db.commit(self.revision, changes)?;
        *self = next;
        Ok(status)
    }
}
#[test]
fn isolation() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut db = Profile::open(&d.path().join("db"), "u")?;
    let mut t = Topology::default();
    for host in [Partition::User, Partition::TeamHomes] {
        let result = t.apply(&mut db, &host, "w", "t", "l", Edit::Admit("g"), 0);
        assert_eq!(result.is_ok(), host == Partition::User)
    }
    let restored = Topology::load(&db.snapshot()?)?;
    assert!(restored.get(&Partition::TeamHomes, "w").is_none());
    assert_eq!(restored.hosts().collect::<Vec<_>>(), ["local"]);
    t.apply(&mut db, &Partition::User, "w", "t", "l", Edit::Withdraw, 1)?;
    assert!(
        t.apply(
            &mut db,
            &Partition::User,
            "w",
            "t",
            "l",
            Edit::Admit("g"),
            2
        )
        .is_err()
    );
    Ok(())
}
