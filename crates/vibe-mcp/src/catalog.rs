#![deny(unsafe_code)]
//! Secret-free host catalog. Credentials are opaque vault references, never bridge arguments.
pub mod settings;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use vibe_safefs::Project;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub enabled: bool,
    pub transport: Transport,
    pub credential_refs: BTreeMap<String, String>,
    pub workspace: Option<String>,
    #[serde(default)]
    pub included: Option<BTreeSet<String>>,
    pub excluded: BTreeSet<String>,
    pub disabled_agents: BTreeSet<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Transport {
    Command {
        program: String,
        args: Vec<String>,
        shared: bool,
    },
    Http {
        url: String,
    },
}
#[derive(Default, Serialize, Deserialize)]
pub struct Catalog {
    pub revision: u64,
    pub entries: BTreeMap<String, Entry>,
}
pub enum Edit {
    Register(Value),
    Set(String, Entry),
    Remove(String),
    Exclude {
        id: String,
        workspace: String,
        excluded: bool,
    },
}
fn valid(v: &str) -> bool {
    !v.is_empty()
        && !v.starts_with('-')
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
impl Catalog {
    /// Scope toggles merge into the latest revision. Other writes require an exact revision.
    pub fn access(state: &Path, change: Option<(u64, Edit)>) -> Result<Self> {
        let project = Project::open(state)?;
        let root = project.root_dir()?;
        root.verify_user_owned_parent()?;
        let _lock = root.private_lock("catalog.lock")?;
        let mut c: Self = match root.read_private_metadata("catalog.json", 1024 * 1024)? {
            Some(bytes) => serde_json::from_slice(&bytes)?,
            None => Self::default(),
        };
        if let Some((revision, edit)) = change {
            ensure!(
                revision == c.revision || matches!(edit, Edit::Exclude { .. }),
                "catalog changed"
            );
            match edit {
                Edit::Register(value) => {
                    let settings: settings::ServerSettings = serde_json::from_value(value)?;
                    settings.register(&mut c)?;
                }
                Edit::Set(id, e) => {
                    ensure!(valid(&id) && e.workspace.as_deref().is_none_or(valid));
                    c.entries.insert(id, e);
                }
                Edit::Remove(id) => {
                    ensure!(c.entries.remove(&id).is_some());
                }
                Edit::Exclude {
                    id,
                    workspace,
                    excluded,
                } => {
                    ensure!(valid(&workspace));
                    let e = c
                        .entries
                        .get_mut(&id)
                        .ok_or_else(|| anyhow::anyhow!("unknown server"))?;
                    if excluded {
                        e.excluded.insert(workspace);
                    } else {
                        e.excluded.remove(&workspace);
                        if let Some(ids) = &mut e.included {
                            ids.insert(workspace);
                        }
                    }
                }
            }
            c.revision = c
                .revision
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("revision overflow"))?;
            let bytes = serde_json::to_vec(&c)?;
            ensure!(bytes.len() <= 1024 * 1024);
            project.write_atomic_in_with_mode(&root, "catalog.json", &bytes, Some(0o600))?;
        }
        Ok(c)
    }
    pub fn launch(&self, workspace: &str, agent: &str) -> Result<Value> {
        ensure!(valid(workspace) && valid(agent));
        let mut servers = BTreeMap::new();
        for (id, e) in &self.entries {
            if !e.enabled
                || e.disabled_agents.contains(agent)
                || e.included
                    .as_ref()
                    .is_some_and(|ids| !ids.contains(workspace))
                || e.excluded.contains(workspace)
                || e.workspace.as_deref().is_some_and(|w| w != workspace)
            {
                continue;
            }
            ensure!(valid(id));
            let action = match e.transport {
                Transport::Command { shared: false, .. } => "exec",
                _ => "connect",
            };
            servers.insert(id,json!({"command":"vibe","args":["agents","mcp",action,"--id",id,"--agent",agent,"--workspace",workspace]}));
        }
        Ok(json!({"mcpServers":servers}))
    }
    /// Publish only into a fresh per-run private directory. Caller retains it until pane exit.
    pub fn launch_file(
        &self,
        state: &Path,
        run: &str,
        workspace: &str,
        agent: &str,
    ) -> Result<std::path::PathBuf> {
        ensure!(valid(run) && run != "." && run != "..");
        let data = serde_json::to_vec(&self.launch(workspace, agent)?)?;
        let p = Project::open(state)?;
        let root = p.root_dir()?;
        root.verify_user_owned_parent()?;
        let dir = root.create_private_child_exclusive(run)?;
        p.publish_new_in_with_mode(&dir, "servers.json", &data, Some(0o600))?;
        Ok(dir.path().join("servers.json"))
    }
}
/// Persist alongside the edited config through the caller's consent-plan transaction.
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Ledger(BTreeMap<String, String>);
fn hash(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}
impl Ledger {
    pub fn plan(
        &self,
        current: &Value,
        desired: BTreeMap<String, Value>,
    ) -> Result<(String, Value, Ledger)> {
        let mut next = current.clone();
        let object = next
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("invalid config"))?;
        let mut owned = Self::default();
        for (k, digest) in &self.0 {
            if object.get(k).is_some_and(|v| hash(v) == *digest) {
                object.remove(k);
            }
        }
        for (k, v) in desired {
            ensure!(!object.contains_key(&k), "unowned or edited entry");
            owned.0.insert(k.clone(), hash(&v));
            object.insert(k, v);
        }
        Ok((hash(&json!([current, self, next, owned])), next, owned))
    }
    pub fn apply(
        &mut self,
        current: &mut Value,
        desired: BTreeMap<String, Value>,
        consent: &str,
    ) -> Result<()> {
        let (plan, next, ledger) = self.plan(current, desired)?;
        ensure!(plan == consent, "exact plan required");
        *current = next;
        *self = ledger;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_edits() {
        let mut ledger = Ledger::default();
        let mut v = json!({"other":1});
        let desired = BTreeMap::from([("owned".into(), json!(1))]);
        let plan = ledger.plan(&v, desired.clone()).unwrap().0;
        ledger.apply(&mut v, desired, &plan).unwrap();
        let stale = ledger.plan(&v, BTreeMap::new()).unwrap().0;
        v["owned"] = json!(2);
        assert!(ledger.apply(&mut v, BTreeMap::new(), &stale).is_err());
        assert_eq!(ledger.plan(&v, BTreeMap::new()).unwrap().1, v);
    }
}

impl Ledger {
    pub fn load(state: &Path) -> Result<Self> {
        let root = Project::open(state)?.root_dir()?;
        root.verify_user_owned_parent()?;
        match root.read_private_metadata("ownership.json", 1024 * 1024)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Self::default()),
        }
    }
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
    pub fn reconcile(
        state: &Path,
        current: &mut Value,
        desired: BTreeMap<String, Value>,
        consent: &str,
    ) -> Result<()> {
        let p = Project::open(state)?;
        let root = p.root_dir()?;
        root.verify_user_owned_parent()?;
        let _lock = root.private_lock("ownership.lock")?;
        let (hash, next, owned) = Self::load(state)?.plan(current, desired)?;
        ensure!(hash == consent, "exact plan required");
        let data = serde_json::to_vec(&owned)?;
        ensure!(data.len() <= 1024 * 1024);
        p.write_atomic_in_with_mode(&root, "ownership.json", &data, Some(0o600))?;
        *current = next;
        Ok(())
    }
}
/// Keep a clone for every pane that uses the same launch file.
#[derive(Clone)]
pub struct Launch(std::sync::Arc<LaunchPath>);
struct LaunchPath(std::path::PathBuf);
impl Drop for LaunchPath {
    fn drop(&mut self) {
        if std::fs::remove_file(&self.0).is_ok() {
            let _ = std::fs::remove_dir(self.0.parent().unwrap());
        }
    }
}
impl Launch {
    pub fn path(&self) -> &Path {
        &self.0.0
    }
}
impl Catalog {
    pub fn retain_launch(
        &self,
        state: &Path,
        run: &str,
        workspace: &str,
        agent: &str,
    ) -> Result<Launch> {
        Ok(Launch(std::sync::Arc::new(LaunchPath(
            self.launch_file(state, run, workspace, agent)?,
        ))))
    }
}
#[cfg(all(test, unix))]
#[test]
fn private_ledger_and_live_launch() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path();
    std::fs::set_permissions(state, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut current = json!({});
    let desired = BTreeMap::from([("hooks:one".into(), json!(1))]);
    let hash = Ledger::default().plan(&current, desired.clone()).unwrap().0;
    Ledger::reconcile(state, &mut current, desired, &hash).unwrap();
    assert_eq!(
        std::fs::metadata(state.join("ownership.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let undo = Ledger::load(state)
        .unwrap()
        .plan(&current, BTreeMap::new())
        .unwrap()
        .0;
    current["hooks:one"] = json!(2);
    assert!(Ledger::reconcile(state, &mut current, BTreeMap::new(), &undo).is_err());
    let lead = Catalog::default()
        .retain_launch(state, "run", "work", "agy")
        .unwrap();
    let pane = lead.clone();
    let path = pane.path().to_owned();
    drop(lead);
    assert!(path.exists());
    drop(pane);
    assert!(!path.exists());
}

pub mod host;
