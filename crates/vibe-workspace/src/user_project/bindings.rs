//! Shared settings-store wire model for override bindings and user controls.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING");
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use vibe_safefs::ExternalStore;

/// One named project override mapping.
pub type Binding = Mapping;
pub const FILE: &str = "override-bindings.toml";
const CAP: usize = 1024 * 1024;
#[derive(Clone, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub kind: String,
    pub root: String,
    pub node: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stealth: Option<bool>,
    pub alias: String,
    pub id: String,
    pub enabled: bool,
    pub identities: Vec<Identity>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverrideBindings {
    pub schema: u32,
    pub bindings: Vec<Binding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_controls: Vec<UserControl>,
}
impl Default for OverrideBindings {
    fn default() -> Self {
        Self {
            schema: 1,
            bindings: Vec::new(),
            user_controls: Vec::new(),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserControl {
    pub identity: Identity,
    pub user_enabled: bool,
}
pub fn read(store: &ExternalStore) -> Result<OverrideBindings> {
    let Some(bytes) = store.read_stable_bounded(FILE, CAP)? else {
        return Ok(OverrideBindings::default());
    };
    parse(std::str::from_utf8(&bytes.bytes)?)
}

/// Decode and validate the entire mapping before exposing a selectable row.
pub fn parse(text: &str) -> Result<OverrideBindings> {
    let mapping: OverrideBindings =
        toml::from_str(text).context("invalid override binding mapping; restore it explicitly")?;
    if !matches!(mapping.schema, 1 | 2)
        || (mapping.schema == 1 && !mapping.user_controls.is_empty())
    {
        bail!("unsupported override binding mapping schema");
    }
    let mut aliases = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut identities = std::collections::BTreeSet::new();
    for row in &mapping.bindings {
        validate_alias(&row.alias)?;
        if row.id.len() != 32
            || !row.id.bytes().all(|c| c.is_ascii_alphanumeric())
            || !aliases.insert(&row.alias)
            || !ids.insert(&row.id)
            || row.identities.is_empty()
        {
            bail!("invalid or duplicate override binding identity");
        }
        for identity in &row.identities {
            if !valid_identity(identity) || !identities.insert(identity) {
                bail!("invalid or duplicate override project locator");
            }
        }
    }
    let mut controls = std::collections::BTreeSet::new();
    for row in &mapping.user_controls {
        if !valid_identity(&row.identity) || !controls.insert(&row.identity) {
            bail!("invalid or duplicate personal layer project control");
        }
    }
    Ok(mapping)
}
fn valid_identity(identity: &Identity) -> bool {
    matches!(identity.kind.as_str(), "git" | "directory")
        && Path::new(&identity.root).is_absolute()
        && !identity.node.is_empty()
        && !identity.node.split('/').any(|part| part == "..")
}
pub fn validate_alias(alias: &str) -> Result<()> {
    if alias.is_empty()
        || alias.len() > 80
        || !alias
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        bail!(
            "override_alias_invalid: override alias {alias} must be 1-80 ASCII letters, digits, '-' or '_' (violates spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING; fix: choose an alias such as work or client-a)"
        );
    }
    Ok(())
}
pub fn override_root(settings: &Path, binding: &Binding) -> PathBuf {
    settings.join("project-overrides").join(&binding.id)
}

/// Resolve the effective override project root: `<settings>/project-overrides/<id>`
/// when it holds `vibe.toml` directly, or the external directory named by
/// `<settings>/project-overrides/<id>/location.toml`.
pub fn resolve_override_root(settings: &Path, binding: &Binding) -> Result<PathBuf> {
    super::location::resolve_slot(settings, &binding.id)
}
