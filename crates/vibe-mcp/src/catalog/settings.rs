#![deny(unsafe_code)]
//! Personal agents.mcp settings. File synchronization still requires the exact preview digest.
use super::*;

#[derive(Deserialize)]
pub struct ServerSettings {
    server_name_and_transport: Server,
    command_launch_details: Option<Command>,
    http_connection_details: Option<Http>,
    #[serde(default)]
    per_agent_enablement: BTreeSet<String>,
    #[serde(default)]
    shared_process: bool,
    #[serde(default)]
    workspace_scope: Scope,
    #[serde(default)]
    agent_file_sync_consent: BTreeMap<String, bool>,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Scope {
    default_for_future: Option<bool>,
    enabled: Vec<String>,
    disabled: Vec<String>,
}
#[derive(Deserialize)]
struct Server {
    name: String,
    transport: String,
}
#[derive(Deserialize)]
struct Command {
    program: String,
    #[serde(default)]
    args: Vec<String>,
}
#[derive(Deserialize)]
struct Http {
    url: String,
}
impl ServerSettings {
    /// Register a new server without replacing an existing entry's exclusions or vault bindings.
    pub(super) fn register(self, catalog: &mut Catalog) -> Result<()> {
        let server = &self.server_name_and_transport;
        ensure!(valid(&server.name) && server.name.len() <= 64);
        let scope = self.workspace_scope;
        ensure!(scope.enabled.len() <= 1000 && scope.disabled.len() <= 1000);
        let excluded: BTreeSet<_> = scope.disabled.into_iter().collect();
        ensure!(
            excluded.iter().all(|w| valid(w))
                && scope
                    .enabled
                    .iter()
                    .all(|w| valid(w) && !excluded.contains(w))
        );
        ensure!(self.per_agent_enablement.iter().all(|id| valid(id)));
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
            disabled_agents: self.per_agent_enablement,
        };
        catalog.entries.insert(server.name.clone(), entry);
        Ok(())
    }
    pub fn sync(
        &self,
        agent: &str,
        state: &Path,
        current: &mut Value,
        desired: BTreeMap<String, Value>,
        digest: &str,
    ) -> Result<()> {
        ensure!(
            valid(agent) && self.agent_file_sync_consent.get(agent) == Some(&true),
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
    Catalog::access(state, Some((0, Edit::Register(input.clone())))).unwrap();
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
            .sync("other", state, &mut current, desired.clone(), &digest)
            .is_err()
    );
    settings
        .sync("pi", state, &mut current, desired, &digest)
        .unwrap();
}
