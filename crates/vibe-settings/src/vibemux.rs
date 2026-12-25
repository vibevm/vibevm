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

pub fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    for (name, kind, default, description) in [
        (
            "leader",
            KeyType::Enum,
            Value::from("ctrl-b"),
            "Leader key: ctrl-b or f12",
        ),
        (
            "ribbon_mode",
            KeyType::Enum,
            Value::from("auto-hide"),
            "Ribbon: auto-hide, tabs-only or expanded",
        ),
        (
            "dock_visibility",
            KeyType::Enum,
            Value::from("always"),
            "Dock: always, auto-hide or off",
        ),
        (
            "reduced_motion",
            KeyType::Bool,
            Value::Boolean(false),
            "Reduce UI motion",
        ),
        (
            "trusted_repos",
            KeyType::Array,
            Value::Array(vec![]),
            "Trusted repository identities (user machine only)",
        ),
        (
            "grids",
            KeyType::Table,
            Value::Table(Table::new()),
            "Named layouts with optional startup commands",
        ),
    ] {
        let scope = if name == "trusted_repos" {
            Scope::Machine
        } else {
            Scope::User
        };
        let meta = KeyMeta::new(format!("vibemux.{name}"), kind, scope, description)?
            .with_default(default);
        schema.register(if name == "grids" {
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

pub fn parse(source: &str) -> Result<Table, String> {
    toml::from_str(source).map_err(|e| e.to_string())
}

/// The identity must come from the caller, never the shared document.
pub fn resolve(raw: LayeredRaw, repo: &str) -> Result<Preferences, String> {
    let mut schema = Schema::new();
    register(&mut schema).map_err(|e| e.to_string())?;
    let trusted = !repo.is_empty()
        && raw
            .l1
            .get("vibemux")
            .and_then(|v| v.get("trusted_repos"))
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(repo)));
    let prefs = resolve_with_trust(raw, &schema, Table::new(), Table::new(), trusted);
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
