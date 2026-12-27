#![deny(unsafe_code)]
//! Personal agents.mcp settings. File synchronization still requires the exact preview digest.
use super::*;

#[derive(Clone, Deserialize)]
pub struct ServerSettings {
    server_name_and_transport: Server,
    command_launch_details: Option<Command>,
    http_connection_details: Option<Http>,
    #[serde(default)]
    per_agent_enablement: Compat<BTreeSet<String>, BTreeMap<String, bool>>,
    #[serde(default)]
    shared_process: bool,
    #[serde(default)]
    workspace_scope: Compat<Scope, bool>,
    #[serde(default)]
    agent_file_sync_consent: Compat<BTreeMap<String, bool>, bool>,
}
#[derive(Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Scope {
    default_for_future: Option<bool>,
    enabled: Vec<String>,
    disabled: Vec<String>,
}
#[derive(Clone, Deserialize)]
struct Server {
    name: String,
    transport: String,
}
#[derive(Clone, Deserialize)]
struct Command {
    program: String,
    #[serde(default)]
    args: Vec<String>,
}
#[derive(Clone, Deserialize)]
struct Http {
    url: String,
}
#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum Compat<T, L> {
    Current(T),
    Legacy(L),
}
impl<T: Default, L> Default for Compat<T, L> {
    fn default() -> Self {
        Self::Current(T::default())
    }
}
impl ServerSettings {
    pub fn register(&self, state: &Path, workspace: &str, revision: u64) -> Result<Catalog> {
        let mut settings = self.clone();
        if matches!(settings.workspace_scope, Compat::Legacy(true)) {
            settings.workspace_scope = Compat::Current(Scope {
                default_for_future: Some(false),
                enabled: vec![workspace.into()],
                disabled: vec![],
            });
        }
        Catalog::access(state, Some((revision, Edit::Register(settings))))
    }

    /// Apply only the named host register. Keep vault bindings and independent
    /// disable/workspace guards; use the snapshot revision to reject a racing edit.
    pub fn upsert(&self, state: &Path) -> Result<Catalog> {
        let mut desired = Catalog::default();
        self.clone().insert(&mut desired)?;
        let (id, mut entry) = desired.entries.pop_first().unwrap();
        let current = Catalog::access(state, None)?;
        if let Some(old) = current.entries.get(&id) {
            entry.credential_refs.clone_from(&old.credential_refs);
            entry.workspace.clone_from(&old.workspace);
            entry.enabled = old.enabled;
            if serde_json::to_value(old)? == serde_json::to_value(&entry)? {
                return Ok(current);
            }
        }
        Catalog::access(state, Some((current.revision, Edit::Set(id, entry))))
    }

    /// Register a new server without replacing an existing entry's exclusions or vault bindings.
    pub(super) fn insert(self, catalog: &mut Catalog) -> Result<()> {
        let server = &self.server_name_and_transport;
        ensure!(valid(&server.name) && server.name.len() <= 64);
        let scope = match self.workspace_scope {
            Compat::Current(s) => s,
            Compat::Legacy(false) => Scope::default(),
            Compat::Legacy(true) => anyhow::bail!("workspace required"),
        };
        let disabled_agents = match self.per_agent_enablement {
            Compat::Current(ids) => ids,
            Compat::Legacy(map) => map
                .into_iter()
                .filter_map(|(id, on)| (!on).then_some(id))
                .collect(),
        };
        ensure!(scope.enabled.len() <= 1000 && scope.disabled.len() <= 1000);
        let excluded: BTreeSet<_> = scope.disabled.into_iter().collect();
        ensure!(
            excluded.iter().all(|w| valid(w))
                && scope
                    .enabled
                    .iter()
                    .all(|w| valid(w) && !excluded.contains(w))
        );
        ensure!(disabled_agents.iter().all(|id| valid(id)));
        ensure!(
            !catalog.entries.contains_key(&server.name),
            "server already registered"
        );
        let transport = match server.transport.as_str() {
            "command" => {
                let c = self
                    .command_launch_details
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing command"))?;
                ensure!(
                    !c.program.trim().is_empty()
                        && !c.program.contains('\0')
                        && c.args.iter().all(|s| !s.contains('\0'))
                );
                Transport::Command {
                    program: c.program.clone(),
                    args: c.args.clone(),
                    shared: self.shared_process,
                }
            }
            "http" => {
                let h = self
                    .http_connection_details
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing endpoint"))?;
                let authority = h
                    .url
                    .strip_prefix("https://")
                    .or_else(|| h.url.strip_prefix("http://"))
                    .and_then(|v| v.split('/').next())
                    .unwrap_or_default();
                ensure!(
                    !authority.is_empty()
                        && !h.url.contains(['@', '?', '#', '\\'])
                        && !h.url.contains(char::is_whitespace)
                );
                Transport::Http { url: h.url.clone() }
            }
            _ => anyhow::bail!("unknown transport"),
        };
        let entry = Entry {
            enabled: true,
            transport,
            credential_refs: Default::default(),
            workspace: None,
            included: (scope.default_for_future == Some(false))
                .then(|| scope.enabled.into_iter().collect()),
            excluded,
            disabled_agents,
        };
        catalog.entries.insert(server.name.clone(), entry);
        Ok(())
    }
    pub fn sync(
        &self,
        state: &Path,
        current: &mut Value,
        desired: BTreeMap<String, Value>,
        digest: &str,
    ) -> Result<()> {
        ensure!(
            matches!(self.agent_file_sync_consent, Compat::Legacy(true)),
            "agent-specific consent required"
        );
        Ledger::reconcile(state, current, desired, digest)
    }
    pub fn sync_for(
        &self,
        agent: &str,
        state: &Path,
        current: &mut Value,
        desired: BTreeMap<String, Value>,
        digest: &str,
    ) -> Result<()> {
        ensure!(
            valid(agent)
                && matches!(&self.agent_file_sync_consent,Compat::Current(map) if map.get(agent)==Some(&true)),
            "file sync disabled"
        );
        Ledger::reconcile(state, current, desired, digest)
    }
}

#[cfg(all(test, unix))]
#[test]
fn registered_scope_enablement_and_file_consent() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path();
    std::fs::set_permissions(state, std::fs::Permissions::from_mode(0o700)).unwrap();
    let input = json!({"server_name_and_transport":{"name":"one","transport":"command"},"command_launch_details":{"program":"tool"},"workspace_scope":{"default_for_future":false,"enabled":["a","b"],"disabled":["c"]},"per_agent_enablement":["codex"],"agent_file_sync_consent":{"pi":true}});
    Catalog::access(
        state,
        Some((
            0,
            Edit::Register(serde_json::from_value(input.clone()).unwrap()),
        )),
    )
    .unwrap();
    let c = Catalog::access(state, None).unwrap();
    for (w, a, visible) in [
        ("a", "pi", true),
        ("b", "pi", true),
        ("c", "pi", false),
        ("d", "pi", false),
        ("a", "codex", false),
    ] {
        assert_eq!(c.launch(w, a).unwrap().to_string().contains("one"), visible);
    }
    let settings: ServerSettings = serde_json::from_value(input).unwrap();
    let mut current = json!({});
    let desired = BTreeMap::from([("one".into(), json!(1))]);
    let digest = Ledger::default().plan(&current, desired.clone()).unwrap().0;
    assert!(
        settings
            .sync_for("other", state, &mut current, desired.clone(), &digest)
            .is_err()
    );
    settings
        .sync_for("pi", state, &mut current, desired, &digest)
        .unwrap();
}

#[test]
fn http_endpoint_validation() {
    let accepts = |url: &str| {
        let settings: ServerSettings = serde_json::from_value(json!({
            "server_name_and_transport": {"name": "demo", "transport": "http"},
            "http_connection_details": {"url": url}
        }))
        .unwrap();
        settings.insert(&mut Catalog::default()).is_ok()
    };
    for url in ["http://127.0.0.1:8080/mcp", "https://api.example/mcp"] {
        assert!(accepts(url), "{url}");
    }
    for url in [
        "ftp://host",
        "javascript:alert(1)",
        "file:///path",
        "http:///path",
        "https://",
        "http://user@host",
        "https://host?q",
        "http://host#fragment",
        r"http://host\path",
        "http://host/a b",
        "http://host\nheader",
    ] {
        assert!(!accepts(url), "{url}");
    }
}
