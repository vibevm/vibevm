//! Persistent settings and verified local torrent payload cache.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-REDIRECT");

use std::path::{Path, PathBuf};

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vibe_safefs::{Pinned, Project, ensure_safe_component};

use crate::spot::wire::{MAX_ENCRYPTED_TOTAL_BYTES, is_hex_sha256};

const MAX_CATALOG_BYTES: usize = 8 * 1024 * 1024;
const MAX_METAINFO_BYTES: usize = 2 * 1024 * 1024;

pub type TorrentStoreError = anyhow::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TorrentSettings {
    pub dht_enabled: bool,
    pub utp_enabled: bool,
    pub upnp_enabled: bool,
    pub listen_port: Option<u16>,
    pub default_trackers: Vec<String>,
    pub keep_seeding_after_download: bool,
    pub download_timeout_secs: u64,
    pub max_upload_kbps: Option<u64>,
    pub max_download_kbps: Option<u64>,
}

impl Default for TorrentSettings {
    fn default() -> Self {
        Self {
            dht_enabled: true,
            utp_enabled: true,
            upnp_enabled: false,
            listen_port: None,
            default_trackers: Vec::new(),
            keep_seeding_after_download: true,
            download_timeout_secs: 120,
            max_upload_kbps: None,
            max_download_kbps: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TorrentRole {
    Seed,
    Downloaded,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TorrentCatalogEntry {
    pub info_hash: String,
    pub name: String,
    pub repo_name: Option<String>,
    pub repo_id: Option<String>,
    pub package_coord: Option<String>,
    pub encrypted: bool,
    pub payload_sha256: String,
    pub content_sha256: Option<String>,
    pub total_bytes: u64,
    pub trackers: Vec<String>,
    pub magnet_uri: String,
    pub torrent_file_path: PathBuf,
    pub payload_dir: PathBuf,
    pub payload_filename: String,
    pub paused: bool,
    pub role: TorrentRole,
    pub created_at_unix: u64,
}

/// All I/O is relative to pinned no-follow directory capabilities. Catalog
/// paths are validated, never used as authority for reads or deletions.
pub struct TorrentStore {
    project: Project,
    root: Pinned,
}

impl TorrentStore {
    /// `settings_dir` must already exist and be an absolute no-follow path.
    pub fn open(settings_dir: &Path) -> Result<Self> {
        let settings = Project::open(settings_dir)?;
        let root = settings.dir(&["torrent"], true)?;
        let project = Project::open(root.path())?;
        let root = project.root_dir()?;
        Ok(Self { project, root })
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }

    pub fn load_settings(&self) -> Result<TorrentSettings> {
        match self
            .project
            .read_file_bounded_in(&self.root, "settings.toml", 64 * 1024)?
        {
            Some(bytes) => Ok(toml::from_str(std::str::from_utf8(&bytes)?)?),
            None => Ok(TorrentSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &TorrentSettings) -> Result<()> {
        let bytes = toml::to_string_pretty(settings)?.into_bytes();
        ensure!(
            bytes.len() <= 64 * 1024,
            "torrent settings exceed byte limit"
        );
        self.write(&self.root, "settings.toml", &bytes)
    }

    pub fn list_entries(&self) -> Result<Vec<TorrentCatalogEntry>> {
        let Some(bytes) =
            self.project
                .read_file_bounded_in(&self.root, "catalog.json", MAX_CATALOG_BYTES)?
        else {
            return Ok(Vec::new());
        };
        let entries: Vec<TorrentCatalogEntry> = serde_json::from_slice(&bytes)?;
        let mut hashes = std::collections::HashSet::new();
        for entry in &entries {
            self.validate_entry(entry)?;
            ensure!(
                hashes.insert(&entry.info_hash),
                "duplicate torrent catalog entry"
            );
        }
        Ok(entries)
    }

    pub fn get_entry(&self, info_hash: &str) -> Result<Option<TorrentCatalogEntry>> {
        validate_info_hash(info_hash)?;
        Ok(self
            .list_entries()?
            .into_iter()
            .find(|e| e.info_hash == info_hash))
    }

    pub fn upsert_entry(&self, entry: TorrentCatalogEntry) -> Result<()> {
        self.validate_entry(&entry)?;
        let _lock = self.project.lock("catalog.lock")?;
        let mut entries = self.list_entries()?;
        if let Some(existing) = entries.iter_mut().find(|e| e.info_hash == entry.info_hash) {
            *existing = entry;
        } else {
            entries.push(entry);
        }
        self.save_entries(&entries)
    }

    pub fn set_paused(&self, info_hash: &str, paused: bool) -> Result<()> {
        validate_info_hash(info_hash)?;
        let _lock = self.project.lock("catalog.lock")?;
        let mut entries = self.list_entries()?;
        let Some(entry) = entries.iter_mut().find(|e| e.info_hash == info_hash) else {
            bail!("torrent catalog entry not found");
        };
        entry.paused = paused;
        self.save_entries(&entries)
    }

    pub fn remove_entry(&self, info_hash: &str, delete_files: bool) -> Result<bool> {
        validate_info_hash(info_hash)?;
        let _lock = self.project.lock("catalog.lock")?;
        let mut entries = self.list_entries()?;
        let Some(index) = entries.iter().position(|e| e.info_hash == info_hash) else {
            return Ok(false);
        };
        if delete_files {
            // Derived paths only: even a forged catalog cannot select another tree.
            self.project
                .remove_dir_all_if_present(&format!("seeds/{info_hash}"))?;
            if let Some(meta) = self.project.dir_if_present(&["metainfo"])? {
                self.project
                    .remove_file_in(&meta, &format!("{info_hash}.torrent"))?;
            }
        }
        entries.remove(index);
        self.save_entries(&entries)?;
        Ok(true)
    }

    pub fn payload_dir(&self, info_hash: &str) -> Result<PathBuf> {
        validate_info_hash(info_hash)?;
        Ok(self.root.path().join("seeds").join(info_hash))
    }

    pub fn metainfo_path(&self, info_hash: &str) -> Result<PathBuf> {
        validate_info_hash(info_hash)?;
        Ok(self
            .root
            .path()
            .join("metainfo")
            .join(format!("{info_hash}.torrent")))
    }

    /// Persist only bytes verified against the authenticated redirect digest.
    pub fn save_verified_payload(
        &self,
        info_hash: &str,
        filename: &str,
        bytes: &[u8],
        expected_sha256: &str,
    ) -> Result<PathBuf> {
        validate_info_hash(info_hash)?;
        ensure_safe_component(filename)?;
        ensure!(
            bytes.len() <= MAX_ENCRYPTED_TOTAL_BYTES,
            "torrent payload exceeds byte limit"
        );
        ensure!(is_hex_sha256(expected_sha256), "invalid payload SHA-256");
        ensure!(
            digest(bytes) == expected_sha256,
            "torrent payload digest mismatch"
        );
        let directory = self.project.dir(&["seeds", info_hash], true)?;
        self.write(&directory, filename, bytes)?;
        Ok(directory.join(filename))
    }

    pub fn save_metainfo(&self, info_hash: &str, bytes: &[u8]) -> Result<PathBuf> {
        validate_info_hash(info_hash)?;
        ensure!(
            !bytes.is_empty() && bytes.len() <= MAX_METAINFO_BYTES,
            "invalid metainfo byte length"
        );
        let directory = self.project.dir(&["metainfo"], true)?;
        let filename = format!("{info_hash}.torrent");
        self.write(&directory, &filename, bytes)?;
        Ok(directory.join(&filename))
    }

    pub fn read_metainfo(&self, info_hash: &str) -> Result<Option<Vec<u8>>> {
        validate_info_hash(info_hash)?;
        let Some(directory) = self.project.dir_if_present(&["metainfo"])? else {
            return Ok(None);
        };
        self.project.read_file_bounded_in(
            &directory,
            &format!("{info_hash}.torrent"),
            MAX_METAINFO_BYTES,
        )
    }

    /// A corrupt or wrong-digest cache item is a miss, never trusted plaintext.
    pub fn cached_payload(
        &self,
        info_hash: &str,
        expected_sha256: &str,
    ) -> Result<Option<Vec<u8>>> {
        validate_info_hash(info_hash)?;
        ensure!(is_hex_sha256(expected_sha256), "invalid payload SHA-256");
        let Some(entry) = self.get_entry(info_hash)? else {
            return Ok(None);
        };
        if entry.payload_sha256 != expected_sha256 {
            return Ok(None);
        }
        let Some(directory) = self.project.dir_if_present(&["seeds", info_hash])? else {
            return Ok(None);
        };
        let Some(bytes) = self.project.read_file_bounded_in(
            &directory,
            &entry.payload_filename,
            MAX_ENCRYPTED_TOTAL_BYTES,
        )?
        else {
            return Ok(None);
        };
        Ok(
            (bytes.len() as u64 == entry.total_bytes && digest(&bytes) == expected_sha256)
                .then_some(bytes),
        )
    }

    fn write(&self, directory: &Pinned, name: &str, bytes: &[u8]) -> Result<()> {
        self.project
            .write_atomic_durable_in(directory, name, bytes)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        Ok(())
    }

    fn save_entries(&self, entries: &[TorrentCatalogEntry]) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(entries)?;
        ensure!(
            bytes.len() <= MAX_CATALOG_BYTES,
            "torrent catalog exceeds byte limit"
        );
        self.write(&self.root, "catalog.json", &bytes)
    }

    fn validate_entry(&self, entry: &TorrentCatalogEntry) -> Result<()> {
        validate_info_hash(&entry.info_hash)?;
        ensure_safe_component(&entry.payload_filename)?;
        ensure!(
            is_hex_sha256(&entry.payload_sha256),
            "invalid payload SHA-256"
        );
        ensure!(
            entry.content_sha256.as_deref().is_none_or(is_hex_sha256),
            "invalid content SHA-256"
        );
        ensure!(
            entry.total_bytes <= MAX_ENCRYPTED_TOTAL_BYTES as u64,
            "torrent payload exceeds byte limit"
        );
        ensure!(
            entry.payload_dir == self.payload_dir(&entry.info_hash)?,
            "catalog payload path escapes store"
        );
        ensure!(
            entry.torrent_file_path == self.metainfo_path(&entry.info_hash)?,
            "catalog metainfo path escapes store"
        );
        Ok(())
    }
}

pub fn validate_info_hash(info_hash: &str) -> Result<()> {
    ensure!(
        info_hash.len() == 40
            && info_hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid torrent info hash"
    );
    Ok(())
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
