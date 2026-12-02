//! Authenticated JSON payloads for `meta` and `redirect` Spot documents
//! (`PROP-087#WIRE-INDEX`, `#WIRE-REDIRECT`, `#WIRE-FREEZE`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-INDEX");

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use vibe_core::spot::SpotTransportKind;

use super::{MAX_PARTS_PER_PUBLICATION, SpotWireError, is_hex_sha256, is_valid_id};

pub const SPOT_META_PROTOCOL: &str = "vibe-spot-meta/1";
pub const SPOT_REDIRECT_PROTOCOL: &str = "vibe-spot-redirect/1";

/// Allowed entry kinds inside a META snapshot (META itself is never an entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpotEntryKind {
    Package,
    Redirect,
}

/// One catalog row inside `SpotMetaSnapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotMetaEntry {
    pub group: String,
    pub name: String,
    pub version: String,
    pub pub_id: String,
    pub kind: SpotEntryKind,
    pub content_sha256: String,
    pub doc_sha256: String,
    pub part_count: u16,
    pub part_locators: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Full authenticated META snapshot (`vibe-spot-meta/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotMetaSnapshot {
    pub schema: u32,
    pub protocol: String,
    pub repo_id: String,
    pub generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predecessor_doc_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_features: Vec<String>,
    pub entries: Vec<SpotMetaEntry>,
}

impl SpotMetaSnapshot {
    pub fn empty(repo_id: impl Into<String>) -> Self {
        Self {
            schema: 1,
            protocol: SPOT_META_PROTOCOL.to_owned(),
            repo_id: repo_id.into(),
            generation: 0,
            predecessor_doc_sha256: None,
            required_features: Vec::new(),
            entries: Vec::new(),
        }
    }

    pub fn from_json_bytes(
        bytes: &[u8],
        expected_repo_id: Option<&str>,
    ) -> Result<Self, SpotWireError> {
        let snapshot: Self = serde_json::from_slice(bytes)
            .map_err(|_| SpotWireError::InvalidPayload("malformed META JSON"))?;
        snapshot.validate(expected_repo_id)?;
        Ok(snapshot)
    }

    pub fn to_json_bytes(&self) -> Result<Vec<u8>, SpotWireError> {
        self.validate(None)?;
        serde_json::to_vec(self)
            .map_err(|_| SpotWireError::InvalidPayload("failed to serialize META"))
    }

    pub fn validate(&self, expected_repo_id: Option<&str>) -> Result<(), SpotWireError> {
        if self.schema != 1 || self.protocol != SPOT_META_PROTOCOL {
            return Err(SpotWireError::InvalidPayload(
                "unsupported META schema or protocol",
            ));
        }
        if !self.required_features.is_empty() {
            return Err(SpotWireError::InvalidPayload(
                "unsupported META required_features",
            ));
        }
        if !is_valid_id(&self.repo_id) {
            return Err(SpotWireError::InvalidPayload("invalid META repo_id"));
        }
        if let Some(want) = expected_repo_id
            && self.repo_id != want
        {
            return Err(SpotWireError::InvalidPayload(
                "META belongs to foreign repo_id",
            ));
        }
        if self.generation == 0 {
            if self.predecessor_doc_sha256.is_some() {
                return Err(SpotWireError::InvalidPayload(
                    "initial META generation 0 must omit predecessor_doc_sha256",
                ));
            }
        } else {
            let pred =
                self.predecessor_doc_sha256
                    .as_deref()
                    .ok_or(SpotWireError::InvalidPayload(
                        "non-initial META requires predecessor_doc_sha256",
                    ))?;
            if !is_hex_sha256(pred) {
                return Err(SpotWireError::InvalidPayload(
                    "invalid predecessor_doc_sha256",
                ));
            }
        }
        let mut coords = BTreeSet::new();
        for entry in &self.entries {
            if entry.group.trim().is_empty()
                || entry.name.trim().is_empty()
                || semver::Version::parse(&entry.version).is_err()
                || !is_valid_id(&entry.pub_id)
                || !is_hex_sha256(&entry.content_sha256)
                || !is_hex_sha256(&entry.doc_sha256)
                || entry.part_count == 0
                || usize::from(entry.part_count) > MAX_PARTS_PER_PUBLICATION
                || entry.part_locators.is_empty()
                || entry.part_locators.iter().any(|l| l.trim().is_empty())
            {
                return Err(SpotWireError::InvalidPayload("invalid META entry"));
            }
            let key = (
                entry.group.as_str(),
                entry.name.as_str(),
                entry.version.as_str(),
            );
            if !coords.insert(key) {
                return Err(SpotWireError::InvalidPayload(
                    "duplicate coordinate in META",
                ));
            }
        }
        Ok(())
    }
}

/// Authenticated typed redirect payload (`vibe-spot-redirect/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotRedirectPayload {
    pub schema: u32,
    pub protocol: String,
    pub target_type: SpotTransportKind,
    pub target_locator: String,
    pub expected_doc_sha256: String,
    pub expected_content_sha256: String,
    /// Optional BEP-3 metainfo for peers that cannot discover it via magnet alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torrent_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_pub_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_features: Vec<String>,
}

impl SpotRedirectPayload {
    pub(crate) fn torrent_bytes(&self) -> Result<Option<Vec<u8>>, SpotWireError> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        const LIMIT: usize = 2 * 1024 * 1024;
        let Some(text) = &self.torrent_b64 else {
            return Ok(None);
        };
        if text.is_empty() || text.len() > LIMIT.div_ceil(3) * 4 {
            return Err(SpotWireError::InvalidPayload(
                "invalid torrent metainfo size",
            ));
        }
        let bytes = STANDARD
            .decode(text)
            .map_err(|_| SpotWireError::InvalidPayload("invalid torrent metainfo encoding"))?;
        if bytes.len() > LIMIT {
            return Err(SpotWireError::InvalidPayload(
                "invalid torrent metainfo size",
            ));
        }
        Ok(Some(bytes))
    }

    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, SpotWireError> {
        let payload: Self = serde_json::from_slice(bytes)
            .map_err(|_| SpotWireError::InvalidPayload("malformed redirect JSON"))?;
        payload.validate()?;
        Ok(payload)
    }

    pub fn to_json_bytes(&self) -> Result<Vec<u8>, SpotWireError> {
        self.validate()?;
        serde_json::to_vec(self)
            .map_err(|_| SpotWireError::InvalidPayload("failed to serialize redirect"))
    }

    pub fn validate(&self) -> Result<(), SpotWireError> {
        if self.schema != 1 || self.protocol != SPOT_REDIRECT_PROTOCOL {
            return Err(SpotWireError::InvalidPayload(
                "unsupported redirect schema or protocol",
            ));
        }
        if !self.required_features.is_empty() {
            return Err(SpotWireError::InvalidPayload(
                "unsupported redirect required_features",
            ));
        }
        if self.target_locator.trim().is_empty()
            || !is_hex_sha256(&self.expected_doc_sha256)
            || !is_hex_sha256(&self.expected_content_sha256)
        {
            return Err(SpotWireError::InvalidPayload("invalid redirect fields"));
        }
        if let Some(pub_id) = &self.target_pub_id
            && !is_valid_id(pub_id)
        {
            return Err(SpotWireError::InvalidPayload(
                "invalid redirect target_pub_id",
            ));
        }
        self.torrent_bytes()?;
        Ok(())
    }
}

#[cfg(test)]
mod torrent_redirect_tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    #[test]
    fn legacy_redirects_and_bounded_embedded_metainfo() {
        let wire = serde_json::json!({"schema":1,"protocol":SPOT_REDIRECT_PROTOCOL,"target_type":"torrent","target_locator":"magnet:?xt=urn:btih:example","expected_doc_sha256":"a".repeat(64),"expected_content_sha256":"b".repeat(64)});
        let mut payload =
            SpotRedirectPayload::from_json_bytes(&serde_json::to_vec(&wire).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&payload.to_json_bytes().unwrap()).unwrap(),
            wire
        );
        for n in [1, 2 * 1024 * 1024] {
            let bytes = vec![42; n];
            payload.torrent_b64 = Some(STANDARD.encode(&bytes));
            assert_eq!(payload.torrent_bytes().unwrap(), Some(bytes));
        }
        for bad in [
            String::new(),
            "%%%".into(),
            STANDARD.encode(vec![0; 2 * 1024 * 1024 + 1]),
        ] {
            payload.torrent_b64 = Some(bad);
            assert!(payload.validate().is_err());
        }
    }
}
