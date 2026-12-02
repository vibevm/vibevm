//! Package publication request and result.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use super::PeerId;
use std::path::PathBuf;
/// Request to publish one package directory to a Spot repository.
#[derive(Debug, Clone)]
pub struct PublishPackageRequest {
    pub torrent: Option<TorrentPublishTarget>,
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

/// Local settings and trackers for an explicitly selected BitTorrent payload carrier.
#[derive(Debug, Clone)]
pub struct TorrentPublishTarget {
    pub settings_dir: PathBuf,
    pub trackers: Vec<String>,
    pub repo_name: Option<String>,
}

impl TorrentPublishTarget {
    /// Resolve the configured payload carrier without silently falling back to Telegram.
    pub fn from_endpoint(
        settings_dir: &std::path::Path,
        repo_name: &str,
        endpoint: Option<&vibe_core::spot::SpotEndpointDecl>,
    ) -> Result<Option<Self>, super::SpotPublishError> {
        let Some(endpoint) = endpoint else {
            return Ok(None);
        };
        let kind = endpoint.r#type.or_else(|| {
            endpoint
                .url
                .as_deref()
                .and_then(crate::spot::route::infer_transport_kind)
        });
        match kind {
            Some(vibe_core::spot::SpotTransportKind::Torrent) => Ok(Some(Self {
                settings_dir: settings_dir.to_path_buf(),
                repo_name: Some(repo_name.to_owned()),
                trackers: endpoint
                    .url
                    .as_ref()
                    .filter(|u| {
                        u.starts_with("udp://")
                            || u.starts_with("http://")
                            || u.starts_with("https://")
                    })
                    .cloned()
                    .into_iter()
                    .collect(),
            })),
            Some(vibe_core::spot::SpotTransportKind::Telegram) | None
                if endpoint.url.is_none() || kind.is_some() =>
            {
                Ok(None)
            }
            _ => Err(super::SpotPublishError::Io(
                "unrecognized Spot payload carrier".into(),
            )),
        }
    }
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
