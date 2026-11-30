//! Package publication request and result.
use super::PeerId;
use std::path::PathBuf;
/// Request to publish one package directory to a Spot repository.
#[derive(Debug, Clone)]
pub struct PublishPackageRequest {
    pub replace: bool,
    pub delete_old: bool,
    pub filename: Option<String>,
    pub new_meta: bool,
    pub zip: bool,
    pub repo_id: String,
    pub peer_id: PeerId,
    pub package_dir: PathBuf,
    pub custom_cover_png: Option<PathBuf>,
    pub description: Option<String>,
    pub max_chunk_plaintext: usize,
    pub op_id: Option<String>,
    /// When true, allows updating cover/description for an identical `content_sha256`
    /// while preserving the exact package identity (`PROP-087#WIRE-PNG`, `PROP-088#UI-PACKAGE`).
    pub presentation_only_update: bool,
}

/// Successful publication outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    pub replaced_existing: bool,
    pub deleted_old_msg_ids: Vec<u64>,
    pub old_delete_error: Option<String>,
    pub meta_reused: bool,
    pub meta_msg_id: Option<u64>,
    pub pub_id: String,
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
    pub doc_sha256: String,
    pub part_msg_ids: Vec<u64>,
    pub meta_generation: u64,
    pub meta_doc_sha256: String,
    pub rebased_concurrent_head: bool,
    pub idempotent_noop: bool,
    pub completed_steps: Vec<String>,
}
