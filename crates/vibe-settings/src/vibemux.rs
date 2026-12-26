#![deny(unsafe_code)]
//! Multiplexer preferences and the editable user layer.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-040#schema");
use crate::{
    loader::LayeredRaw,
    resolver::resolve_with_trust,
    schema::{KeyMeta, KeyType, Schema, SchemaError, Scope},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use toml::{Table, Value};

pub mod keys {
    pub const AGENTS_LAUNCH_SHOW: &str = "agents.launch.show";
    pub const THEME: &str = "vibemux.theme";
    pub const MOUSE: &str = "vibemux.mouse";
    pub const SLIM: &str = "vibemux.slim";
    pub const BROADCAST: &str = "vibemux.broadcast";
    pub const DIRECT_KEYS: &str = "vibemux.direct_keys";
    pub const TMUX_SHIM: &str = "vibemux.tmux_shim";
    pub const RESTORE_ALLOW_LIST: &str = "vibemux.restore.allow_list";
    pub const RESTORE_PROGRAM: &str = "vibemux.restore.program";
    pub const LEADER: &str = "vibemux.leader";
    pub const RIBBON_MODE: &str = "vibemux.ribbon_mode";
    pub const DOCK_VISIBILITY: &str = "vibemux.dock_visibility";
    pub const REDUCED_MOTION: &str = "vibemux.reduced_motion";
    pub const TRUSTED_REPOS: &str = "vibemux.trusted_repos";
    pub const GRIDS: &str = "vibemux.grids";
}

pub fn descriptors() -> &'static Schema {
    static SCHEMA: std::sync::LazyLock<Schema> = std::sync::LazyLock::new(|| {
        let mut schema = Schema::new();
        register(&mut schema).expect("valid preference schema");
        schema
    });
    &SCHEMA
}
pub fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    schema.register(
        KeyMeta::new(
            keys::AGENTS_LAUNCH_SHOW,
            KeyType::Enum,
            Scope::Machine,
            "Launcher visibility: terminal or all",
        )?
        .with_default(Value::from("terminal")),
    )?;
    for (name, kind, default, description) in [
        (
            keys::THEME,
            KeyType::Enum,
            Value::from("system"),
            "Appearance: system, dark or light",
        ),
        (
            keys::MOUSE,
            KeyType::Bool,
            Value::from(true),
            "Enable mouse input",
        ),
        (
            keys::SLIM,
            KeyType::Bool,
            Value::from(true),
            "Use compact chrome",
        ),
        (
            keys::BROADCAST,
            KeyType::Bool,
            Value::from(false),
            "Send keys to all panes",
        ),
        (
            keys::DIRECT_KEYS,
            KeyType::Bool,
            Value::from(false),
            "Enable direct shortcuts",
        ),
        (
            keys::TMUX_SHIM,
            KeyType::Bool,
            Value::from(true),
            "Enable tmux shim",
        ),
        (
            keys::RESTORE_ALLOW_LIST,
            KeyType::Array,
            Value::Array(vec![]),
            "Allowed restore commands",
        ),
        (
            keys::RESTORE_PROGRAM,
            KeyType::String,
            Value::from(""),
            "Restore command",
        ),
        (
            keys::LEADER,
            KeyType::Enum,
            Value::from("ctrl-b"),
            "Leader key: ctrl-b or f12",
        ),
        (
            keys::RIBBON_MODE,
            KeyType::Enum,
            Value::from("auto-hide"),
            "Ribbon: auto-hide, tabs-only or expanded",
        ),
        (
            keys::DOCK_VISIBILITY,
            KeyType::Enum,
            Value::from("always"),
            "Dock: always, auto-hide or off",
        ),
        (
            keys::REDUCED_MOTION,
            KeyType::Bool,
            Value::Boolean(false),
            "Reduce UI motion",
        ),
        (
            keys::TRUSTED_REPOS,
            KeyType::Array,
            Value::Array(vec![]),
            "Trusted repository identities (user machine only)",
        ),
        (
            keys::GRIDS,
            KeyType::Table,
            Value::Table(Table::new()),
            "Named layouts with optional startup commands",
        ),
    ] {
        let scope = if matches!(
            name,
            keys::TRUSTED_REPOS
                | keys::RESTORE_ALLOW_LIST
                | keys::RESTORE_PROGRAM
                | keys::TMUX_SHIM
        ) {
            Scope::Machine
        } else {
            Scope::User
        };
        let meta = KeyMeta::new(name, kind, scope, description)?.with_default(default);
        schema.register(if name == keys::GRIDS {
            meta.restricted()
        } else {
            meta
        })?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Leader {
    CtrlB,
    F12,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RibbonMode {
    AutoHide,
    TabsOnly,
    Expanded,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum DockVisibility {
    Always,
    AutoHide,
    Off,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Grid {
    pub start_cmd: Option<String>,
    #[serde(flatten)]
    pub layout: Table,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Preferences {
    pub leader: Leader,
    pub ribbon_mode: RibbonMode,
    pub dock_visibility: DockVisibility,
    pub reduced_motion: bool,
    pub trusted_repos: Vec<String>,
    pub grids: BTreeMap<String, Grid>,
    #[serde(flatten)]
    extra: Table,
}

pub fn executable(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with("-")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_+-".contains(&c))
        && std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    dir.join(name)
                        .metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                }
                #[cfg(windows)]
                {
                    dir.join(name).with_extension("exe").is_file()
                }
            })
        })
}

pub fn choices(key: &str) -> &'static [&'static str] {
    match key {
        keys::AGENTS_LAUNCH_SHOW => &["terminal", "all"],
        keys::THEME => &["system", "dark", "light"],
        keys::LEADER => &["ctrl-b", "f12"],
        keys::RIBBON_MODE => &["auto-hide", "tabs-only", "expanded"],
        keys::DOCK_VISIBILITY => &["always", "auto-hide", "off"],
        _ => &[],
    }
}
pub fn validate_choice(key: &str, value: &Value) -> Result<(), String> {
    let allowed = choices(key);
    if allowed.is_empty() || value.as_str().is_some_and(|v| allowed.contains(&v)) {
        Ok(())
    } else {
        Err(format!(
            "invalid {key} {value:?}: expected {}",
            allowed.join(", ")
        ))
    }
}

pub fn parse(source: &str) -> Result<Table, String> {
    toml::from_str(source).map_err(|e| e.to_string())
}

/// The identity must come from the caller, never the shared document.
pub fn resolve(mut raw: LayeredRaw, repo: &str) -> Result<Preferences, String> {
    let mut schema = Schema::new();
    register(&mut schema).map_err(|e| e.to_string())?;
    let trusted = !repo.is_empty()
        && raw
            .l1
            .get("vibemux")
            .and_then(|v| v.get("trusted_repos"))
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(repo)));
    // A project must not supply its own startup command and approval list.
    for layer in [&mut raw.l2, &mut raw.l3] {
        if let Some(table) = layer.get_mut("vibemux").and_then(Value::as_table_mut) {
            table.remove("restore");
            table.remove("tmux_shim");
        }
    }
    let prefs = resolve_with_trust(raw, &schema, Table::new(), Table::new(), trusted);
    if !matches!(
        prefs.get("agents.launch.show").and_then(Value::as_str),
        Some("terminal" | "all")
    ) {
        return Err("expected terminal or all for agents.launch.show".into());
    }
    let theme = prefs.get("vibemux.theme");
    if !matches!(
        theme.and_then(Value::as_str),
        Some("system" | "dark" | "light")
    ) {
        return Err(format!(
            "invalid vibemux.theme {theme:?}: expected system, dark or light"
        ));
    }
    prefs
        .get("vibemux")
        .ok_or("missing vibemux settings")?
        .clone()
        .try_into()
        .map_err(|e: toml::de::Error| e.to_string())
}

pub fn render(mut user: Table, settings: &Preferences) -> Result<String, String> {
    let value = Value::try_from(settings).map_err(|e| e.to_string())?;
    user.insert("vibemux".into(), value);
    toml::to_string_pretty(&user).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_enum_validation() {
        let mut raw = LayeredRaw::new();
        let p = resolve(raw.clone(), "repo").unwrap();
        assert_eq!(p.leader, Leader::CtrlB);
        assert_eq!(p.ribbon_mode, RibbonMode::AutoHide);
        assert_eq!(p.dock_visibility, DockVisibility::Always);
        assert!(!p.reduced_motion && p.grids.is_empty() && p.trusted_repos.is_empty());
        raw.l1 = parse("vibemux.leader='bad'").unwrap();
        assert!(resolve(raw, "repo").is_err());
    }
    #[test]
    fn standalone_defaults_and_launch_filter() {
        let mut raw = LayeredRaw::new();
        let p = resolve(raw.clone(), "").unwrap();
        assert_eq!(p.extra["theme"].as_str(), Some("system"));
        for k in ["mouse", "slim", "tmux_shim", "broadcast", "direct_keys"] {
            assert_eq!(
                p.extra[k].as_bool(),
                Some(matches!(k, "mouse" | "slim" | "tmux_shim"))
            );
        }
        raw.l1 = parse("agents.launch.show='all'").unwrap();
        raw.l2 = parse("vibemux.restore.program='sh'\nvibemux.restore.allow_list=['sh']").unwrap();
        let p = resolve(raw.clone(), "").unwrap();
        assert_eq!(p.extra["restore"]["program"].as_str(), Some(""));
        assert!(
            p.extra["restore"]["allow_list"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        raw.l1 = parse("agents.launch.show='other'").unwrap();
        assert!(resolve(raw, "").is_err());
    }
    #[test]
    fn theme_enum() {
        for name in ["light", "dark", "system", "unknown"] {
            let mut raw = LayeredRaw::new();
            raw.l1 = parse(&format!("vibemux.theme={name:?}")).unwrap();
            let result = resolve(raw, "");
            if name == "unknown" {
                assert!(result.unwrap_err().contains(name));
            } else {
                assert_eq!(result.unwrap().extra["theme"].as_str(), Some(name));
            }
        }
    }
    #[test]
    fn grids_merge_only_with_independent_trust() {
        let mut raw = LayeredRaw::new();
        raw.l1 =
            parse("vibemux.trusted_repos=['ok']\n[vibemux.grids.one]\nrows=2\n[vibemux.grids.two]")
                .unwrap();
        raw.l2=parse("vibemux.trusted_repos=['other']\n[vibemux.grids.one]\nstart_cmd='run'\n[vibemux.grids.three]").unwrap();
        raw.l3 = parse("vibemux.trusted_repos=['other']").unwrap();
        let p = resolve(raw.clone(), "other").unwrap();
        assert_eq!(p.trusted_repos, ["ok"]);
        assert_eq!(p.grids.len(), 2);
        assert!(p.grids["one"].start_cmd.is_none());
        let p = resolve(raw, "ok").unwrap();
        assert_eq!(p.grids.len(), 3);
        assert_eq!(p.grids["one"].layout["rows"].as_integer(), Some(2));
        assert_eq!(p.grids["one"].start_cmd.as_deref(), Some("run"));
    }
}
