#![deny(unsafe_code)]
//! Personal agents.mcp settings. File synchronization still requires the exact preview digest.
use super::*;

#[derive(Deserialize)]
pub struct ServerSettings {
    server_name_and_transport: Server,
    command_launch_details: Option<Command>,
    http_connection_details: Option<Http>,
    #[serde(default)]
    per_agent_enablement: BTreeMap<String, bool>,
    #[serde(default)]
    shared_process: bool,
    #[serde(default)]
    workspace_scope: bool,
    #[serde(default)]
    agent_file_sync_consent: bool,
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
    pub fn register(&self, state: &Path, workspace: &str, revision: u64) -> Result<Catalog> {
        let server = &self.server_name_and_transport;
        let catalog = Catalog::access(state, None)?;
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
            workspace: self.workspace_scope.then(|| workspace.into()),
            excluded: Default::default(),
            disabled_agents: self
                .per_agent_enablement
                .iter()
                .filter(|(_, on)| !**on)
                .map(|(name, _)| name.clone())
                .collect(),
        };
        ensure!(catalog.revision == revision, "catalog changed");
        Catalog::access(
            state,
            Some((revision, Edit::Set(server.name.clone(), entry))),
        )
    }
    pub fn sync(
        &self,
        state: &Path,
        current: &mut Value,
        desired: BTreeMap<String, Value>,
        digest: &str,
    ) -> Result<()> {
        ensure!(self.agent_file_sync_consent, "file sync disabled");
        Ledger::reconcile(state, current, desired, digest)
    }
}
