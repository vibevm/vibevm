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
/// Session-local JSON array of explicit exceptions to built-in hides. Never
/// mirror register settings here: agents.browser.hidden_apps wins on conflict.
/// Absence means no exceptions, including after clearing the final exception.
const EXCEPTIONS: &str = "browser.visible-apps.json";
fn put_apps(dir: &Path, root: &mut Table, apps: &BTreeMap<String, bool>) -> io::Result<()> {
    let (hidden, visible): (Vec<_>, Vec<_>) = apps.keys().partition(|k| apps[*k]);
    section(section(root, "agents")?, "browser")?.insert(
        "hidden_apps".into(),
        Toml::Array(hidden.into_iter().cloned().map(Toml::from).collect()),
    );
    if visible.is_empty() {
        return match fs::remove_file(dir.join(EXCEPTIONS)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    store(dir, EXCEPTIONS, &serde_json::to_vec(&visible)?)
}
fn migrate(dir: &Path, root: &mut Table, legacy: Table) -> io::Result<()> {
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
        put_apps(
            dir,
            root,
            &apps.clone().try_into().map_err(io::Error::other)?,
        )?;
    }
    Ok(())
}
pub(super) fn settings(dir: &Path, path: &Path) -> io::Result<Settings> {
    let old = dir.join("browser.toml");
    let root = if old.try_exists()? {
        let legacy = load(&old)?;
        let root = update(path, |root| migrate(dir, root, legacy))?;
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
    match fs::read(dir.join(EXCEPTIONS)) {
        Ok(data) => {
            let names: Vec<String> = serde_json::from_slice(&data)?;
            hidden_apps.extend(names.into_iter().map(|name| (name, false)));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    if let Some(list) = browser.and_then(|b| b.get("hidden_apps")) {
        let names: Vec<String> = list.clone().try_into().map_err(io::Error::other)?;
        hidden_apps.extend(names.into_iter().map(|name| (name, true)));
    }
    let mut settings = Settings {
        hidden_apps,
        ..Default::default()
    };
    settings.apply_preferences(&serde_json::json!({"browser":{
        "agent_browser_use":flag("agent_browser_use",true)?,
        "computer_use":flag("computer_use",false)?,
    }}));
    Ok(settings)
}
pub(super) fn save(dir: &Path, path: &Path, old: &Settings, new: &Settings) -> io::Result<()> {
    update(path, |root| {
        let browser = section(section(root, "agents")?, "browser")?;
        if old.agents_enabled != new.agents_enabled {
            browser.insert("agent_browser_use".into(), new.agents_enabled.into());
        }
        if old.computer_enabled != new.computer_enabled {
            browser.insert("computer_use".into(), new.computer_enabled.into());
        }
        if old.hidden_apps != new.hidden_apps {
            put_apps(dir, root, &new.hidden_apps)?;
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

#[test]
fn explicit_visibility_stays_in_session_state() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("settings.toml");
    let old = settings(dir, &path).unwrap();
    let mut new = old.clone();
    new.hidden_apps.insert("shown".into(), false);
    new.hidden_apps.insert("hidden".into(), true);
    save(dir, &path, &old, &new).unwrap();
    assert!(load(&path).unwrap().get("vibe").is_none());
    assert_eq!(settings(dir, &path).unwrap().hidden_apps, new.hidden_apps);
}

#[test]
fn host_hide_overrides_session_exception_and_clears_stale_state() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("settings.toml");
    fs::write(&path, "agents.browser.hidden_apps=['private']").unwrap();
    fs::write(dir.join(EXCEPTIONS), r#"["private","other"]"#).unwrap();
    let old = settings(dir, &path).unwrap();
    assert!(old.hidden_apps["private"]);
    assert!(!old.hidden_apps["other"]);
    let mut new = old.clone();
    new.hidden_apps.remove("other");
    save(dir, &path, &old, &new).unwrap();
    assert!(!dir.join(EXCEPTIONS).exists());
    assert_eq!(settings(dir, &path).unwrap().hidden_apps, new.hidden_apps);
}
