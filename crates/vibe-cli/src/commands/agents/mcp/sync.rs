#![deny(unsafe_code)]
use super::*;
use vibe_mcp::catalog::{Ledger, settings::ServerSettings};

pub(super) fn sync_host_settings(state: &Path) -> Result<Option<ServerSettings>> {
    let Some(path) = vibe_core::settings::settings_toml_path().filter(|p| p.is_absolute()) else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let root: toml::Table =
        toml::from_str(&text).map_err(|_| anyhow::anyhow!("invalid host settings"))?;
    let Some(mcp) = root
        .get("agents")
        .and_then(|a| a.get("mcp"))
        .filter(|m| m.get("server_name_and_transport").is_some())
    else {
        return Ok(None);
    };
    let settings: ServerSettings = mcp
        .clone()
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid MCP settings"))?;
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(state)?;
    settings.upsert(state)?;
    Ok(Some(settings))
}

pub(super) fn sync_file(
    state: &Path,
    agent: &str,
    workspace: &str,
    digest: Option<String>,
) -> Result<()> {
    let settings =
        sync_host_settings(state)?.ok_or_else(|| anyhow::anyhow!("no configured server"))?;
    let catalog = vibe_mcp::catalog::Catalog::access(state, None)?;
    let mut launch = catalog.launch(workspace, agent)?;
    let desired: std::collections::BTreeMap<String, Value> =
        serde_json::from_value(launch["mcpServers"].take())?;
    use std::io::{IsTerminal, Write};
    use vibe_mcp::listener::storage;
    let dir = storage::agent_directory(state, agent)?;
    let project = vibe_safefs::Project::open(dir.path())?;
    let _lock = storage::lock(&dir, "sync.lock")?;
    let mut config: Value = match storage::read(&dir, "servers.json", 1024 * 1024)? {
        Some(bytes) => serde_json::from_slice(&bytes)?,
        None => json!({"mcpServers":{}}),
    };
    let current = config
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("invalid agent config"))?
        .entry("mcpServers")
        .or_insert_with(|| json!({}));
    let hash = if let Some(hash) = digest {
        hash
    } else {
        let (hash, next, _) = Ledger::load(dir.path())?.plan(current, desired.clone())?;
        println!("{}", json!({"digest":hash,"mcpServers":next}));
        if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
            return Ok(());
        }
        eprint!(
            "Write MCP servers to {}? [y/N] ",
            dir.join("servers.json").display()
        );
        std::io::stderr().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        ensure!(
            answer.trim().eq_ignore_ascii_case("y"),
            "file sync cancelled"
        );
        hash
    };
    settings.sync_for(agent, dir.path(), current, desired, &hash)?;
    storage::write(
        &project,
        &dir,
        "servers.json",
        &serde_json::to_vec(&config)?,
    )?;
    Ok(())
}
