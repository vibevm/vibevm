#![deny(unsafe_code)]
//! Trust is not a general checkout overlay: L2 never participates, and a
//! settings.local.toml delivered by a clone cannot establish its own authority.
use super::{INVALID, Result, read};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Policy {
    DoNotTouch,
    Ask,
    PreTrust,
}

fn agents(dir: &Path, name: &str) -> Result<toml::Table> {
    match dir.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Ok(m) if m.is_dir() => (),
        _ => return Err(INVALID),
    }
    let Some(bytes) = read(&dir.join(name))? else {
        return Ok(Default::default());
    };
    let mut doc: toml::Table =
        toml::from_str(std::str::from_utf8(&bytes).map_err(|_| INVALID)?).map_err(|_| INVALID)?;
    match doc.remove("agents") {
        Some(toml::Value::Table(t)) => Ok(t),
        None => Ok(Default::default()),
        _ => Err(INVALID),
    }
}

fn repo(agents: &toml::Table) -> Result<Option<bool>> {
    let Some(section) = agents.get("repo") else {
        return Ok(None);
    };
    match section
        .as_table()
        .ok_or(INVALID)?
        .get("agent_workspace_trust")
    {
        None => Ok(None),
        Some(v) if v.as_str() == Some("pre-trust") => Ok(Some(true)),
        Some(v) if v.as_str() == Some("agent-asks") => Ok(Some(false)),
        _ => Err(INVALID),
    }
}

fn local(workspace: &Path) -> Result<Option<bool>> {
    for root in workspace.ancestors() {
        for name in [".vibe", ".vibevm"] {
            let dir = root.join(name);
            match dir.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Ok(m) if m.is_dir() => return repo(&agents(&dir, "settings.local.toml")?),
                _ => return Err(INVALID),
            }
        }
        if root.join(".git").try_exists()? {
            break;
        }
    }
    Ok(None)
}

fn enabled(settings: &toml::Table) -> bool {
    settings
        .get("workspace_trust")
        .is_none_or(|value| value.as_str() == Some("ask") || value.as_bool() == Some(true))
}

// Explicit, hash-confirmed changes still require global permission, but
// never need automatic pre-trust and must not consult caller-supplied paths.
pub(crate) fn allows_changes() -> bool {
    crate::sessions::history::host_dir()
        .and_then(|host| agents(&host, "settings.toml").ok())
        .is_some_and(|settings| enabled(&settings))
}

fn resolve(host: &Path, workspace: &Path, inherited: bool) -> Result<Policy> {
    let settings = agents(host, "settings.toml")?;
    if !enabled(&settings) {
        return Ok(Policy::DoNotTouch);
    }
    // The host can explicitly opt in or inherit the launcher's opt-in. L3
    // may narrow that authorization, never override a host veto.
    if repo(&settings)?.unwrap_or(inherited) && local(workspace)? != Some(false) {
        Ok(Policy::PreTrust)
    } else {
        Ok(Policy::Ask)
    }
}

pub(crate) fn policy(workspace: &Path) -> Policy {
    let inherited = std::env::var("VIBE_AGENT_WORKSPACE_TRUST").as_deref() == Ok("pre-trust");
    crate::sessions::history::host_dir()
        .and_then(|host| resolve(&host, workspace, inherited).ok())
        .unwrap_or(Policy::DoNotTouch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn checkout_cannot_grant_pretrust_or_override_host_veto() {
        let host = tempfile::tempdir().unwrap();
        let checkout = tempfile::tempdir().unwrap();
        let dir = checkout.path().join(".vibe");
        fs::create_dir(&dir).unwrap();
        let decide = |inherit| resolve(host.path(), checkout.path(), inherit).unwrap();
        let grant = "[agents.repo]\nagent_workspace_trust='pre-trust'";
        fs::write(dir.join("settings.toml"), grant).unwrap();
        assert_eq!(decide(false), Policy::Ask);
        fs::write(dir.join("settings.local.toml"), grant).unwrap();
        assert_eq!(decide(false), Policy::Ask);
        let file = host.path().join("settings.toml");
        fs::write(&file, grant.replace("pre-trust", "agent-asks")).unwrap();
        assert_eq!(decide(true), Policy::Ask);
        fs::write(
            &file,
            format!("agents.workspace_trust='do-not-touch'\n{grant}"),
        )
        .unwrap();
        assert_eq!(decide(true), Policy::DoNotTouch);
        fs::write(&file, format!("agents.workspace_trust='ask'\n{grant}")).unwrap();
        assert_eq!(decide(false), Policy::PreTrust);
        fs::write(
            dir.join("settings.local.toml"),
            grant.replace("pre-trust", "agent-asks"),
        )
        .unwrap();
        assert_eq!(decide(true), Policy::Ask);
    }
}
