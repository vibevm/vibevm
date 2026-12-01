//! Bounded package history and file references only; never caption/editor contents.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{TuiStoreLayout, safe_alias, safe_path};

const MAX_ENTRIES: usize = 32;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackageRef {
    pub repo: String,
    pub scope: String,
    pub registry_identity: String,
    pub group: String,
    pub name: String,
    pub version: String,
}

impl PackageRef {
    pub(crate) fn valid(&self) -> bool {
        safe_alias(&self.repo)
            && matches!(self.scope.as_str(), "project" | "user" | "global")
            && self.registry_identity.len() == 64
            && self
                .registry_identity
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
            && self.group.len() <= 256
            && self.name.len() <= 256
            && self.version.len() <= 128
            && vibe_core::Group::parse(&self.group).is_ok()
            && vibe_core::PackageName::parse(&self.name).is_ok()
            && semver::Version::parse(&self.version).is_ok()
    }

    pub(crate) fn coordinate(&self) -> String {
        format!("{}/{}@{}", self.group, self.name, self.version)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileDraft {
    pub cover: Option<PathBuf>,
    pub caption: Option<PathBuf>,
}

impl FileDraft {
    pub(crate) fn sanitize(&mut self) {
        for path in [&mut self.cover, &mut self.caption] {
            if path
                .as_ref()
                .is_some_and(|p| !p.is_absolute() || !safe_path(p))
            {
                *path = None;
            }
        }
    }

    fn empty(&self) -> bool {
        self.cover.is_none() && self.caption.is_none()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DraftEntry {
    package: PackageRef,
    files: FileDraft,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct PacksState {
    schema: u32,
    recent: Vec<PackageRef>,
    drafts: Vec<DraftEntry>,
}

impl Default for PacksState {
    fn default() -> Self {
        Self {
            schema: 1,
            recent: Vec::new(),
            drafts: Vec::new(),
        }
    }
}

impl PacksState {
    pub(crate) fn load(layout: &TuiStoreLayout) -> Self {
        let mut state: Self = layout.read_toml(&layout.packs_file());
        state.sanitize();
        state
    }

    pub(crate) fn save(&self, layout: &TuiStoreLayout) -> std::io::Result<()> {
        let mut safe = self.clone();
        safe.sanitize();
        layout.write_toml(&layout.packs_file(), &safe)
    }

    pub(crate) fn sanitize(&mut self) {
        if self.schema != 1 {
            *self = Self::default();
            return;
        }
        let mut seen = Vec::new();
        self.recent.retain(|p| {
            if seen.len() >= MAX_ENTRIES || !p.valid() || seen.contains(p) {
                return false;
            }
            seen.push(p.clone());
            seen.len() <= MAX_ENTRIES
        });
        seen.clear();
        self.drafts.retain_mut(|d| {
            d.files.sanitize();
            if seen.len() >= MAX_ENTRIES
                || !d.package.valid()
                || d.files.empty()
                || seen.contains(&d.package)
            {
                return false;
            }
            seen.push(d.package.clone());
            seen.len() <= MAX_ENTRIES
        });
    }

    pub(crate) fn recent(&self) -> &[PackageRef] {
        &self.recent
    }

    pub(crate) fn viewed(&mut self, package: PackageRef) {
        if !package.valid() {
            return;
        }
        self.recent.retain(|p| p != &package);
        self.recent.insert(0, package);
        self.sanitize();
    }

    pub(crate) fn draft(&self, package: &PackageRef) -> Option<FileDraft> {
        if !package.valid() {
            return None;
        }
        let mut files = self
            .drafts
            .iter()
            .find(|d| &d.package == package)?
            .files
            .clone();
        files.sanitize();
        (!files.empty()).then_some(files)
    }

    pub(crate) fn remember_draft(&mut self, package: PackageRef, mut files: FileDraft) {
        self.clear_draft(&package);
        files.sanitize();
        if package.valid() && !files.empty() {
            self.drafts.insert(0, DraftEntry { package, files });
        }
        self.sanitize();
    }

    pub(crate) fn clear_draft(&mut self, package: &PackageRef) {
        self.drafts.retain(|d| &d.package != package);
    }
}

#[cfg(test)]
#[path = "packs_tests.rs"]
mod tests;
