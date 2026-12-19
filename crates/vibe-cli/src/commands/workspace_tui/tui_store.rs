#![deny(unsafe_code)]
//! Coordinated, bounded storage for non-secret TUI preferences.
//!
//! Reads are side-effect free. Callers own their schema and must sanitize all
//! persisted user values with the filters below; serialization is not redaction.
use std::{
    io,
    path::{Path, PathBuf},
};

use serde::{Serialize, de::DeserializeOwned};

#[allow(dead_code)] // Typed contributor state is consumed by the upcoming contributor screen.
pub(crate) mod contrib;
pub(super) mod dir_meta_cache;
pub(super) mod filesystem;
mod filters;
pub(super) mod network;
pub(super) mod packs;
pub(super) mod repositories;
#[cfg(test)]
mod tests;
pub(crate) mod tree;
pub(super) mod workspace_db;
#[cfg(test)]
mod workspace_db_tests;
pub(super) mod workspace_worker;

pub(crate) use filters::{safe_alias, safe_path};

pub(crate) const MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TuiStoreLayout {
    settings_dir: PathBuf,
}

impl TuiStoreLayout {
    /// Does not inspect or create the supplied directory. Unsafe paths fail I/O.
    pub(crate) fn from_settings_dir(path: impl Into<PathBuf>) -> Self {
        Self {
            settings_dir: path.into(),
        }
    }

    /// Resolve the canonical settings root, without creating anything.
    pub(crate) fn discover() -> Option<Self> {
        let layout = Self::from_settings_dir(vibe_core::settings::settings_dir()?);
        filesystem::validate_ancestors(&layout.settings_dir).ok()?;
        Some(layout)
    }

    pub(super) fn settings_dir(&self) -> &Path {
        &self.settings_dir
    }
    pub(crate) fn root(&self) -> PathBuf {
        self.settings_dir.join("tui")
    }
    pub(crate) fn editor_docs_file(&self) -> PathBuf {
        self.root().join("editor").join("docs.toml")
    }
    pub(crate) fn files_dir(&self) -> PathBuf {
        self.root().join("files")
    }
    pub(crate) fn files_file(&self) -> PathBuf {
        self.files_dir().join("state.toml")
    }
    pub(crate) fn tree_dir(&self) -> PathBuf {
        self.root().join("tree")
    }
    pub(crate) fn tg_dir(&self) -> PathBuf {
        self.root().join("tg")
    }
    pub(crate) fn packs_dir(&self) -> PathBuf {
        self.root().join("packs")
    }
    pub(crate) fn repos_dir(&self) -> PathBuf {
        self.root().join("repos")
    }
    pub(crate) fn contrib_dir(&self) -> PathBuf {
        self.root().join("contrib")
    }
    pub(crate) fn shell_file(&self) -> PathBuf {
        self.root().join("shell.toml")
    }
    pub(crate) fn tree_file(&self) -> PathBuf {
        self.tree_dir().join("state.toml")
    }
    pub(crate) fn tg_file(&self) -> PathBuf {
        self.tg_dir().join("state.toml")
    }
    pub(crate) fn packs_file(&self) -> PathBuf {
        self.packs_dir().join("state.toml")
    }
    pub(crate) fn repos_file(&self) -> PathBuf {
        self.repos_dir().join("state.toml")
    }
    pub(crate) fn contrib_file(&self) -> PathBuf {
        self.contrib_dir().join("state.toml")
    }
    pub(crate) fn publish_defaults_file(&self) -> PathBuf {
        self.packs_dir().join("publish-defaults.json")
    }
    pub(crate) fn legacy_publish_defaults_file(&self) -> PathBuf {
        self.settings_dir.join("cache/tui-publish-defaults.json")
    }

    pub(crate) fn read_toml<T: DeserializeOwned + Default>(&self, path: &Path) -> T {
        self.read_bytes(path)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub(crate) fn write_toml<T: Serialize>(&self, path: &Path, value: &T) -> io::Result<()> {
        let text = toml::to_string(value).map_err(io::Error::other)?;
        self.write_bytes(path, text.as_bytes())
    }

    /// Legacy reads are allowed only at the known publish-defaults cache path.
    pub(crate) fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.check_path(path, false)?;
        filesystem::read(path)
    }

    /// Only descendants of this layout's TUI root may be written.
    pub(crate) fn write_bytes(&self, path: &Path, value: &[u8]) -> io::Result<()> {
        self.check_path(path, true)?;
        if value.len() > MAX_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "TUI state exceeds 2 MiB",
            ));
        }
        filesystem::write(path, value)
    }

    fn check_path(&self, path: &Path, writing: bool) -> io::Result<()> {
        filesystem::validate_path(&self.settings_dir)?;
        filesystem::validate_path(path)?;
        let root = self.root();
        if (path.starts_with(&root) && path != root)
            || (!writing && path == self.legacy_publish_defaults_file())
        {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "path is outside TUI store",
            ))
        }
    }
}
