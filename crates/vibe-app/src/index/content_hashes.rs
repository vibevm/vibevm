//! Content identities live beside the proxy-compatible application index.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#proxy-index-upgrade");
use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use super::Index;
use crate::error::StateError;
use crate::settings::{SettingsRoot, io, write_atomic};

const PROTOCOL: &str = "vibe-user-application-hashes/1";

#[derive(Default, Serialize, Deserialize)]
struct Document {
    protocol: String,
    installations: BTreeMap<String, String>,
}

/// Package identities for installed application keys, kept outside the proxy index.
/// ```
/// use vibe_app::{ContentHashes, SettingsRoot};
/// let home = tempfile::tempdir()?;
/// let settings = SettingsRoot::new(home.path());
/// assert!(ContentHashes::load(&settings).installations.is_empty());
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Default)]
pub struct ContentHashes {
    pub installations: BTreeMap<String, String>,
}

impl ContentHashes {
    pub fn load(settings: &SettingsRoot) -> Self {
        let path = settings.applications_dir().join("content-hashes.json");
        let Some(document) = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Document>(&bytes).ok())
        else {
            return Self::default();
        };
        if document.protocol != PROTOCOL {
            return Self::default();
        }
        Self {
            installations: document.installations,
        }
    }

    pub fn record(settings: &SettingsRoot, key: &str, hash: &str) -> Result<(), StateError> {
        let mut hashes = Self::load(settings);
        hashes.installations.insert(key.into(), hash.into());
        hashes.save(settings)
    }

    pub fn remove(settings: &SettingsRoot, key: &str) -> Result<(), StateError> {
        let mut hashes = Self::load(settings);
        hashes.installations.remove(key);
        hashes.save(settings)
    }

    pub fn save(&self, settings: &SettingsRoot) -> Result<(), StateError> {
        let path = settings.applications_dir().join("content-hashes.json");
        if self.installations.is_empty() {
            return match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(io("removing", &path, e)),
            };
        }
        let document = Document {
            protocol: PROTOCOL.into(),
            installations: self.installations.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&document).map_err(|e| StateError::Index {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        bytes.push(b'\n');
        write_atomic(&path, &bytes)
    }
}

impl Index {
    pub(super) fn read_content_hashes(&mut self, settings: &SettingsRoot) {
        let hashes = ContentHashes::load(settings);
        for (key, record) in &mut self.installations {
            record.content_hash = hashes.installations.get(key).cloned();
        }
    }

    pub(crate) fn content_hashes(&self) -> ContentHashes {
        ContentHashes {
            installations: self
                .installations
                .iter()
                .filter_map(|(key, record)| {
                    record
                        .content_hash
                        .as_ref()
                        .map(|hash| (key.clone(), hash.clone()))
                })
                .collect(),
        }
    }
}
