//! Contributor workspace preferences only: no captions, credentials or transport config.
use std::{collections::BTreeSet, path::Path};

use serde::{Deserialize, Serialize};

use super::{TuiStoreLayout, safe_alias, safe_path};

#[cfg(test)]
mod tests;

pub(crate) const EVERYTHING_AREA_ID: &str = "everything";
pub(crate) const DEFAULT_AREA_ID: &str = "default";
const MAX_PACKAGES: usize = 256;
const MAX_AREAS: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ManagedPackage {
    pub id: String,
    pub path: String,
    pub staged: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ContribArea {
    pub id: String,
    pub name: String,
    pub package_ids: Vec<String>,
    pub unstaged_package_ids: Vec<String>,
}

/// Independent local paths and Spot aliases; Git always references configured transport.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum PublishTarget {
    Spot { alias: String },
    Local { path: String },
    Git { alias: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MessageMode {
    #[default]
    Text,
    File,
}

/// Preferences contain source references only, never inline caption contents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PublishSettings {
    /// Legacy single Spot target, retained for schema-1 readers.
    pub target_alias: String,
    pub targets: Vec<PublishTarget>,
    pub zip: bool,
    pub replace: bool,
    pub delete_old: bool,
    pub new_meta: bool,
    pub image: String,
    pub message_source: MessageMode,
    pub message_file: String,
    pub min_ms: u64,
    pub max_ms: u64,
}

impl Default for PublishSettings {
    fn default() -> Self {
        Self {
            target_alias: String::new(),
            targets: Vec::new(),
            zip: false,
            replace: false,
            delete_old: false,
            new_meta: false,
            image: String::new(),
            message_source: MessageMode::Text,
            message_file: String::new(),
            min_ms: 1500,
            max_ms: 3500,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AreaPublishDefaults {
    pub area_id: String,
    pub settings: PublishSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PackagePublishDefaults {
    pub package_id: String,
    pub settings: PublishSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ContribStore {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub per_area_staging: bool,
    pub managed_packages: Vec<ManagedPackage>,
    pub areas: Vec<ContribArea>,
    pub default_area_id: String,
    pub area_publish_defaults: Vec<AreaPublishDefaults>,
    pub package_publish_defaults: Vec<PackagePublishDefaults>,
}

impl Default for ContribStore {
    fn default() -> Self {
        Self {
            schema: 1,
            per_area_staging: true,
            managed_packages: Vec::new(),
            areas: vec![
                builtin(EVERYTHING_AREA_ID, "Everything"),
                builtin(DEFAULT_AREA_ID, "Default"),
            ],
            default_area_id: EVERYTHING_AREA_ID.into(),
            area_publish_defaults: Vec::new(),
            package_publish_defaults: Vec::new(),
        }
    }
}

fn builtin(id: &str, name: &str) -> ContribArea {
    ContribArea {
        id: id.into(),
        name: name.into(),
        package_ids: Vec::new(),
        unstaged_package_ids: Vec::new(),
    }
}

// Apply the same closed allowlist to all fields on both persistence boundaries.
// This intentionally rejects sensitive-looking metadata rather than redacting it.
fn non_secret(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    value.len() <= 2048
        && !value.chars().any(char::is_control)
        && ![
            "://",
            "t.me",
            "telegram.me",
            "joinchat",
            "token",
            "password",
            "secret",
            "invite",
            "api_key",
            "apikey",
            "bearer",
            "session",
            "phone",
            "pin=",
            "key=",
            "?",
            "#",
            "@",
            "+",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        && !value
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| part.len() > 80)
        && value.chars().filter(char::is_ascii_digit).count() < 7
}

fn identifier(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && safe_alias(value) && non_secret(value)
}

fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && non_secret(value)
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
}

impl PublishTarget {
    pub(crate) fn is_safe(&self) -> bool {
        match self {
            Self::Spot { alias } | Self::Git { alias } => identifier(alias),
            Self::Local { path } => {
                !path.is_empty() && safe_path(Path::new(path)) && non_secret(path)
            }
        }
    }
}

impl PublishSettings {
    pub(crate) fn sanitize(&mut self) {
        if !identifier(&self.target_alias) {
            self.target_alias.clear();
        }
        let mut seen = BTreeSet::new();
        self.targets.retain(|target| {
            let key = match target {
                PublishTarget::Spot { alias } => format!("spot:{alias}"),
                PublishTarget::Local { path } => format!("local:{path}"),
                PublishTarget::Git { alias } => format!("git:{alias}"),
            };
            target.is_safe() && seen.len() < 32 && seen.insert(key)
        });
        // Preserve legacy alias-only snapshots unchanged on a read/save roundtrip.
        if !self.targets.is_empty() {
            self.target_alias = match self.targets.first() {
                Some(PublishTarget::Spot { alias }) => alias.clone(),
                _ => String::new(),
            };
        }
        for path in [&mut self.image, &mut self.message_file] {
            if !path.is_empty() && (!safe_path(Path::new(path)) || !non_secret(path)) {
                path.clear();
            }
        }
        self.delete_old &= self.replace;
        self.min_ms = self.min_ms.min(60_000);
        self.max_ms = self.max_ms.clamp(self.min_ms, 60_000);
    }
}

impl ContribStore {
    pub(crate) fn load(layout: &TuiStoreLayout) -> Self {
        let mut store: Self = layout.read_toml(&layout.contrib_file());
        store.sanitize();
        store
    }

    pub(crate) fn save(&self, layout: &TuiStoreLayout) -> std::io::Result<()> {
        let mut clean = self.clone();
        clean.sanitize();
        layout.write_toml(&layout.contrib_file(), &clean)
    }

    /// Reject unsupported schemas, discard unsafe entries, repair built-ins and references.
    /// This is also the boundary for callers constructing or mutating public fields.
    pub(crate) fn sanitize(&mut self) {
        if self.schema != 1 {
            *self = Self::default();
            return;
        }
        let mut package_ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        self.managed_packages.retain(|p| {
            identifier(&p.id)
                && !p.path.is_empty()
                && safe_path(Path::new(&p.path))
                && non_secret(&p.path)
                && !package_ids.contains(&p.id)
                && !paths.contains(&p.path)
                && package_ids.len() < MAX_PACKAGES
                && {
                    package_ids.insert(p.id.clone());
                    paths.insert(p.path.clone());
                    true
                }
        });
        let mut area_ids = BTreeSet::new();
        // Everything is the only undeletable area.
        area_ids.insert(EVERYTHING_AREA_ID.to_owned());
        let mut everything = builtin(EVERYTHING_AREA_ID, "Everything");
        everything.package_ids = self.managed_packages.iter().map(|p| p.id.clone()).collect();
        if let Some(area) = self.areas.iter().find(|a| a.id == EVERYTHING_AREA_ID) {
            everything.unstaged_package_ids = area.unstaged_package_ids.clone();
        }
        let mut areas = vec![everything];
        for mut area in std::mem::take(&mut self.areas) {
            if !identifier(&area.id)
                || !label(&area.name)
                || area_ids.contains(&area.id)
                || areas.len() >= MAX_AREAS
            {
                continue;
            }
            clean_members(&mut area.package_ids, &package_ids);
            area_ids.insert(area.id.clone());
            areas.push(area);
        }
        // A release excluded by the old global switch must not be deployed after upgrade.
        if !self.per_area_staging {
            for area in &mut areas {
                area.unstaged_package_ids.extend(
                    self.managed_packages
                        .iter()
                        .filter(|p| !p.staged)
                        .map(|p| p.id.clone()),
                );
            }
            self.per_area_staging = true;
        }
        for area in &mut areas {
            clean_members(
                &mut area.unstaged_package_ids,
                &area.package_ids.iter().cloned().collect(),
            );
        }
        self.areas = areas;
        if !area_ids.contains(&self.default_area_id) {
            self.default_area_id = EVERYTHING_AREA_ID.into();
        }
        let mut seen = BTreeSet::new();
        self.area_publish_defaults.retain_mut(|entry| {
            if !area_ids.contains(&entry.area_id) || !seen.insert(entry.area_id.clone()) {
                return false;
            }
            entry.settings.sanitize();
            true
        });
        seen.clear();
        self.package_publish_defaults.retain_mut(|entry| {
            if !package_ids.contains(&entry.package_id) || !seen.insert(entry.package_id.clone()) {
                return false;
            }
            entry.settings.sanitize();
            true
        });
    }

    /// Add a managed local package to an explicit area, or the current default.
    /// Staging is stored on the package, independently of area membership.
    pub(crate) fn manage(&mut self, package: ManagedPackage, area_id: Option<&str>) -> bool {
        self.sanitize();
        if !identifier(&package.id)
            || package.path.is_empty()
            || !safe_path(Path::new(&package.path))
            || !non_secret(&package.path)
        {
            return false;
        }
        let target = area_id.unwrap_or(&self.default_area_id).to_owned();
        if !self.areas.iter().any(|a| a.id == target) {
            return false;
        }
        if self
            .managed_packages
            .iter()
            .any(|p| p.path == package.path && p.id != package.id)
        {
            return false;
        }
        let id = package.id.clone();
        if let Some(existing) = self.managed_packages.iter_mut().find(|p| p.id == id) {
            *existing = package;
        } else if self.managed_packages.len() < MAX_PACKAGES {
            self.managed_packages.push(package);
        } else {
            return false;
        }
        if let Some(area) = self.areas.iter_mut().find(|a| a.id == target) {
            area.package_ids.push(id);
        }
        self.sanitize();
        true
    }

    pub(crate) fn is_staged_in(&self, area_id: &str, package_id: &str) -> bool {
        self.areas
            .iter()
            .find(|a| a.id == area_id)
            .is_some_and(|a| {
                a.package_ids.iter().any(|id| id == package_id)
                    && !a.unstaged_package_ids.iter().any(|id| id == package_id)
            })
    }

    pub(crate) fn set_staged_in(&mut self, area_id: &str, package_id: &str, staged: bool) -> bool {
        let Some(area) = self.areas.iter_mut().find(|a| a.id == area_id) else {
            return false;
        };
        if !area.package_ids.iter().any(|id| id == package_id) {
            return false;
        }
        area.unstaged_package_ids.retain(|id| id != package_id);
        if !staged {
            area.unstaged_package_ids.push(package_id.into());
        }
        true
    }

    pub(crate) fn set_staged(&mut self, id: &str, staged: bool) -> bool {
        self.sanitize();
        if let Some(package) = self.managed_packages.iter_mut().find(|p| p.id == id) {
            package.staged = staged;
            true
        } else {
            false
        }
    }
}

fn clean_members(members: &mut Vec<String>, packages: &BTreeSet<String>) {
    let mut seen = BTreeSet::new();
    members.retain(|id| packages.contains(id) && seen.insert(id.clone()));
}
