#![deny(unsafe_code)]
use super::*;
use std::{fs, io::Write, path::Path};
use vibe_agents::state_api::w9_w10::Hosts;
use vibe_settings::persist::patch;

pub(super) fn registered(s: &Settings) -> Table {
    Table::from_iter([
        ("agents.per_agent_availability".into(), menu::disabled(s)),
        ("agents.wordSeparators".into(), s.separators.clone().into()),
        (
            "agents.shell_args".into(),
            V::try_from(s.shell_arguments()).expect("string arguments"),
        ),
        (
            "agents.terminal.windows_shell".into(),
            s.windows.clone().into(),
        ),
        (
            "agents.terminal.windows_powershell_version".into(),
            s.powershell.clone().into(),
        ),
        (
            "agents.terminal.per_workspace_history".into(),
            s.history.into(),
        ),
        ("agents.workspaces.sleep".into(), (s.sleep != 0).into()),
        (
            "agents.workspaces.sleep_minutes".into(),
            V::Integer(if s.sleep == 0 {
                s.sleep_minutes
            } else {
                s.sleep
            } as i64),
        ),
        (
            "agents.hosts.default_host".into(),
            s.launch_host.clone().into(),
        ),
    ])
}

fn put(t: &mut Table, key: &str, v: V) -> Result<()> {
    if let Some((group, name)) = key.split_once('.') {
        let group = t.entry(group).or_insert_with(|| V::Table(Table::new()));
        put(
            group
                .as_table_mut()
                .ok_or_else(|| anyhow::anyhow!("expected settings group"))?,
            name,
            v,
        )
    } else {
        t.entry(key).or_insert(v);
        Ok(())
    }
}
fn convert(raw: &mut Table) -> Result<Vec<String>> {
    let mut old = Table::new();
    if let Some(native) = raw.get_mut("agents_native") {
        let native = native
            .as_table_mut()
            .ok_or_else(|| anyhow::anyhow!("invalid native settings"))?;
        for key in [
            "ssh_hosts",
            "launch",
            "launch_host",
            "args",
            "bell",
            "wrap",
            "separators",
            "history",
            "windows",
            "powershell",
        ] {
            if let Some(v) = native.remove(key) {
                old.insert(key.into(), v);
            }
        }
        if native.is_empty() {
            raw.remove("agents_native");
        }
    }
    let hosts = old
        .remove("ssh_hosts")
        .map(V::try_into::<Vec<String>>)
        .transpose()?
        .unwrap_or_default();
    let agents = raw
        .entry("agents")
        .or_insert_with(|| V::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("expected agents table"))?;
    if let Some(value) = agents.remove("hibernation") {
        let minutes = value.as_integer().filter(|n| (1..=1440).contains(n));
        ensure!(
            minutes.is_some() || value.as_str() == Some("off"),
            "invalid hibernation"
        );
        put(agents, "workspaces.sleep", minutes.is_some().into())?;
        if let Some(minutes) = minutes {
            put(agents, "workspaces.sleep_minutes", minutes.into())?;
        }
    }
    if let Some(hidden) = agents.remove("newMenuHidden") {
        put(agents, "per_agent_availability", hidden)?;
    }
    if let Some(launch) = old.remove("launch") {
        let mut settings = Settings::default();
        settings.launch = launch.try_into()?;
        settings.normalize();
        put(agents, "newMenuOrder", menu::order(&settings))?;
        put(agents, "per_agent_availability", menu::disabled(&settings))?;
    }
    for (from, to) in [
        ("bell", "bell"),
        ("wrap", "wrap"),
        ("separators", "wordSeparators"),
        ("history", "terminal.per_workspace_history"),
        ("args", "shell_args"),
        ("launch_host", "hosts.default_host"),
        ("powershell", "terminal.windows_powershell_version"),
        ("windows", "terminal.windows_shell"),
    ] {
        let Some(mut value) = old.remove(from) else {
            continue;
        };
        if let Some(text) = value.as_str() {
            value = match (from, text) {
                ("args", _) => V::Array(text.lines().map(V::from).collect()),
                ("powershell", "" | "auto") => "auto".into(),
                ("powershell", "5" | "powershell") => "powershell.exe".into(),
                ("powershell", "7" | "pwsh") => "pwsh.exe".into(),
                ("windows", "" | "powershell" | "default") => "powershell.exe".into(),
                ("windows", "pwsh" | "pwsh.exe") => {
                    put(
                        agents,
                        "terminal.windows_powershell_version",
                        "pwsh.exe".into(),
                    )?;
                    "powershell.exe".into()
                }
                ("windows", "cmd" | "bash" | "wsl") => format!("{text}.exe").into(),
                _ => value,
            };
        }
        put(agents, to, value)?;
    }
    if agents.is_empty() {
        raw.remove("agents");
    }
    Ok(hosts)
}
impl Settings {
    pub(in crate::commands::workspace_tui) fn migrate(path: &Path, state: &Path) -> Result<()> {
        if !path.try_exists()? {
            return Ok(());
        }
        let revision = patch::read(path)?;
        let mut raw = vibe_settings::loader::load_layer(path)?;
        if !raw.contains_key("agents_native")
            && raw
                .get("agents")
                .and_then(|v| v.get("hibernation").or_else(|| v.get("newMenuHidden")))
                .is_none()
        {
            return Ok(());
        }
        let before = raw.clone();
        let hosts = convert(&mut raw)?;
        if raw == before {
            return Ok(());
        }
        let mut check = vibe_settings::loader::LayeredRaw::new();
        check.l1 = raw.clone();
        vibe_settings::agents::AgentSettings::resolve(&check).map_err(anyhow::Error::msg)?;
        // Import before deleting the source. A retry after interruption is idempotent.
        if !hosts.is_empty() {
            let mut store = Hosts::open(state)?;
            for address in hosts {
                let name = Hosts::normalize(&address).map_err(anyhow::Error::msg)?;
                if !store.names().any(|h| h.eq_ignore_ascii_case(&name)) {
                    store.edit("add", &name).map_err(anyhow::Error::msg)?;
                }
            }
        }
        // The generic layer writer deliberately restores [agents]. Use the same
        // lock and revision fence for this one cross-namespace replacement.
        let lock = path.with_added_extension("lock");
        patch::check(&lock)?;
        let guard = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock)?;
        guard.try_lock()?;
        ensure!(
            patch::read(path)? == revision,
            "settings changed during migration"
        );
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        let text = fs::read_to_string(path)?;
        for line in text
            .lines()
            .take_while(|line| line.trim().is_empty() || line.trim_start().starts_with('#'))
        {
            writeln!(tmp, "{line}")?;
        }
        tmp.write_all(toml::to_string_pretty(&raw)?.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}
