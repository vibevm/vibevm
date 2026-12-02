//! Typed batch publication requests and secret-free reports.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::spot::{markdown::TelegramEntity, transport::PeerId};

/// Per-package settings. Entity offsets are relative to the description.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchPublishItem {
    pub package_dir: PathBuf,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub custom_cover_png: Option<PathBuf>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub entities: Vec<TelegramEntity>,
    #[serde(default)]
    pub replace: bool,
    #[serde(default)]
    pub delete_old: bool,
    #[serde(default)]
    pub zip: bool,
}

/// All packages are locally validated before obtaining write consent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchPublishRequest {
    pub repo_id: String,
    pub peer_id: PeerId,
    pub items: Vec<BatchPublishItem>,
    #[serde(default)]
    pub new_meta: bool,
    #[serde(default = "default_delay_min")]
    pub delay_min_ms: u64,
    #[serde(default = "default_delay_max")]
    pub delay_max_ms: u64,
    #[serde(default = "default_chunk")]
    pub max_chunk_plaintext: usize,
}
fn default_delay_min() -> u64 {
    1500
}
fn default_delay_max() -> u64 {
    3500
}
fn default_chunk() -> usize {
    1024 * 1024
}

/// An indexed package, or an already indexed identical package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchItemSuccess {
    /// One-based position in the input batch.
    pub index: usize,
    pub package_dir: PathBuf,
    pub group: String,
    pub name: String,
    pub version: String,
    pub pub_id: String,
    pub content_sha256: String,
    pub doc_sha256: String,
    pub part_msg_ids: Vec<u64>,
    pub replaced_existing: bool,
    pub idempotent_noop: bool,
}

/// Upload failure. Sent parts are retained for diagnosis, never blindly deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchItemFailure {
    pub index: usize,
    pub package_dir: PathBuf,
    pub error: String,
    pub sent_part_msg_ids: Vec<u64>,
}

/// Only verified, indexed publications appear in `succeeded`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchPublishOutcome {
    pub meta_generation: u64,
    pub meta_msg_id: Option<u64>,
    pub succeeded: Vec<BatchItemSuccess>,
    pub failed: Vec<BatchItemFailure>,
    pub deleted_old_msg_ids: Vec<u64>,
    pub cleanup_errors: Vec<String>,
}
