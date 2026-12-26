#![deny(unsafe_code)]
use super::*;
use std::path::PathBuf;
use toml::{Table, Value as Toml};

pub(super) fn host_path() -> io::Result<PathBuf> {
    let dir = std::env::var_os("VIBE_SETTINGS")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".vibe"))
        })
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("missing absolute settings directory"))?;
    Ok(dir.join("settings.toml"))
}
pub(crate) fn load(path: &Path) -> io::Result<Table> {
    match fs::read_to_string(path) {
        Ok(data) => toml::from_str(&data).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Table::new()),
        Err(e) => Err(e),
    }
}
pub(crate) fn section<'a>(table: &'a mut Table, key: &str) -> io::Result<&'a mut Table> {
    table
        .entry(key)
        .or_insert_with(|| Toml::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| io::Error::other("invalid policy table"))
}
// Use the host writer's lock. The agent crate has no dependency on the CLI settings library.
pub(crate) fn update(
    path: &Path,
    edit: impl FnOnce(&mut Table) -> io::Result<()>,
) -> io::Result<Table> {
    let dir = path
        .parent()
        .filter(|_| path.is_absolute())
        .ok_or_else(|| io::Error::other("invalid settings path"))?;
    fs::create_dir_all(dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path.with_added_extension("lock"))?;
    lock.lock()?;
    if path.is_symlink() || path.metadata().is_ok_and(|m| m.permissions().readonly()) {
        return Err(io::Error::other("unsafe settings destination"));
    }
    let mut root = load(path)?;
    edit(&mut root)?;
    store(
        dir,
        "settings.toml",
        toml::to_string(&root).map_err(io::Error::other)?.as_bytes(),
    )?;
    Ok(root)
}
fn put_apps(root: &mut Table, apps: &BTreeMap<String, bool>) -> io::Result<()> {
    // The native string list represents hides only; explicit exceptions to
    // built-in hides (e.g. password managers) must also survive a restart.
    let names = |hide| {
        Toml::Array(
            apps.iter()
                .filter(|(_, v)| **v == hide)
                .map(|(name, _)| Toml::from(name.clone()))
                .collect(),
        )
    };
    section(section(root, "agents")?, "browser")?.insert("hidden_apps".into(), names(true));
    section(section(root, "vibe")?, "computer")?.insert("visible_apps".into(), names(false));
    Ok(())
}
fn migrate(root: &mut Table, legacy: Table) -> io::Result<()> {
    let Some(agents) = legacy.get("agents") else {
        return Ok(());
    };
    let browser = section(section(root, "agents")?, "browser")?;
    for (old, new) in [
        ("browser", "agent_browser_use"),
        ("computer", "computer_use"),
    ] {
        if let Some(value) = agents.get(old).and_then(|v| v.get("agents_enabled")) {
            browser.entry(new).or_insert(value.clone());
        }
    }
    if !browser.contains_key("hidden_apps")
        && let Some(apps) = agents.get("computer").and_then(|v| v.get("hidden_apps"))
    {
        put_apps(root, &apps.clone().try_into().map_err(io::Error::other)?)?;
    }
    Ok(())
}
pub(super) fn settings(dir: &Path, path: &Path) -> io::Result<Settings> {
    let old = dir.join("browser.toml");
    let root = if old.try_exists()? {
        let legacy = load(&old)?;
        let root = update(path, |root| migrate(root, legacy))?;
        fs::remove_file(old)?;
        root
    } else {
        load(path)?
    };
    let browser = root.get("agents").and_then(|a| a.get("browser"));
    let flag = |name: &str, default| match browser.and_then(|b| b.get(name)) {
        Some(v) => v
            .as_bool()
            .ok_or_else(|| io::Error::other("invalid policy flag")),
        None => Ok(default),
    };
    let mut hidden_apps = BTreeMap::new();
    for (hide, list) in [
        (
            false,
            root.get("vibe")
                .and_then(|v| v.get("computer"))
                .and_then(|v| v.get("visible_apps")),
        ),
        (true, browser.and_then(|v| v.get("hidden_apps"))),
    ] {
        if let Some(list) = list {
            let names: Vec<String> = list.clone().try_into().map_err(io::Error::other)?;
            hidden_apps.extend(names.into_iter().map(|name| (name, hide)));
        }
    }
    Ok(Settings {
        agents_enabled: flag("agent_browser_use", true)?,
        computer_enabled: flag("computer_use", false)?,
        hidden_apps,
    })
}
pub(super) fn save(path: &Path, old: &Settings, new: &Settings) -> io::Result<()> {
    update(path, |root| {
        let browser = section(section(root, "agents")?, "browser")?;
        if old.agents_enabled != new.agents_enabled {
            browser.insert("agent_browser_use".into(), new.agents_enabled.into());
        }
        if old.computer_enabled != new.computer_enabled {
            browser.insert("computer_use".into(), new.computer_enabled.into());
        }
        if old.hidden_apps != new.hidden_apps {
            put_apps(root, &new.hidden_apps)?;
        }
        Ok(())
    })?;
    Ok(())
}
#[test]
fn browser_migrates_once_without_overwriting_host() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("settings.toml");
    let old = dir.join("browser.toml");
    assert!(settings(dir, &path).unwrap().agents_enabled);
    for legacy in [false, true] {
        fs::write(&old, format!("agents.browser.agents_enabled={legacy}")).unwrap();
        assert!(!settings(dir, &path).unwrap().agents_enabled);
        assert!(!old.exists());
        assert_eq!(
            load(&path).unwrap()["agents"]["browser"]["agent_browser_use"].as_bool(),
            Some(false)
        );
        assert!(!settings(dir, &path).unwrap().agents_enabled);
    }
}
#[test]
// effect-witness: SET-BROWSER-AGENT-BROWSER-USE
fn browser_host_gate() {
    use crate::browser::gate::{Caller, Class};
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let a = Agent {
        name: "a".into(),
        tree: "t".into(),
        turn: 1,
    };
    for enabled in [true, false] {
        fs::write(&path, format!("agents.browser.agent_browser_use={enabled}")).unwrap();
        let allowed = transaction_at(tmp.path(), &path, "t", |_, s| {
            s.gate
                .admit(
                    Caller::Automation(&a),
                    "t",
                    Class::Observe,
                    "snapshot",
                    None,
                )
                .is_ok()
        })
        .unwrap();
        assert_eq!(allowed, enabled);
    }
}
