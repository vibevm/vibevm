//! Verified package-only transfers. Source credentials never enter a destination request.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use std::path::Path;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::{
    catalog::SpotCatalogClient,
    publish::{self, BatchItemFailure, BatchItemSuccess, BatchPublishItem, BatchPublishRequest},
    transport::TelegramTransport,
    wire::{self, VerifiedPackageStage},
};

mod source;
#[cfg(test)]
mod tests;

/// A local or embedded registry uses the same canonical version-directory layout.
pub enum CopySource<'a> {
    Spot(&'a SpotCatalogClient),
    Directory { label: &'a str, root: &'a Path },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyPackagesRequest {
    pub coordinates: Vec<String>,
    pub replace: bool,
    pub delete_old: bool,
    pub new_meta: bool,
    pub delay_min_ms: u64,
    pub delay_max_ms: u64,
}

/// Non-secret identity suitable for binding an owner-reviewed transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyIdentity {
    pub alias: String,
    pub repo_id: String,
    pub peer_id: String,
    pub account_id: String,
}
impl CopyIdentity {
    pub fn from_client(client: &SpotCatalogClient) -> Self {
        Self {
            alias: client.registry_name.clone(),
            repo_id: client.repo_id.clone(),
            peer_id: client.peer.id.0.clone(),
            account_id: client.account.account_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopySelection {
    pub coordinate: String,
    pub content_sha256: String,
    pub target_content_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyPackagesOutcome {
    pub source: String,
    pub target: String,
    pub copied: Vec<BatchItemSuccess>,
    pub skipped: Vec<BatchItemSuccess>,
    pub failed: Vec<BatchItemFailure>,
    pub meta_generation: u64,
    pub deleted_old_msg_ids: Vec<u64>,
    pub cleanup_errors: Vec<String>,
}

/// Owns private immutable stages until the single batch has completed.
pub struct PreparedCopy {
    source: String,
    source_identity: Option<CopyIdentity>,
    target_identity: CopyIdentity,
    selections: Vec<CopySelection>,
    stages: Vec<VerifiedPackageStage>,
    covers: tempfile::TempDir,
    request: BatchPublishRequest,
}
impl PreparedCopy {
    pub fn source_identity(&self) -> Option<&CopyIdentity> {
        self.source_identity.as_ref()
    }
    pub fn target_identity(&self) -> &CopyIdentity {
        &self.target_identity
    }
    pub fn selections(&self) -> &[CopySelection] {
        &self.selections
    }
}

/// Resolve all selections and conflicts before fetching payloads. Every byte is
/// verified and staged before requesting any write approval.
pub fn prepare_copy_packages(
    settings: &Path,
    source: &CopySource<'_>,
    target: &SpotCatalogClient,
    request: &CopyPackagesRequest,
    offline: bool,
) -> Result<PreparedCopy> {
    ensure!(!offline && !target.offline, "offline writes are forbidden");
    ensure!(
        !request.delete_old || request.replace,
        "delete_old requires replace"
    );
    ensure!(
        request.delay_min_ms <= request.delay_max_ms && request.delay_max_ms <= 60_000,
        "copy delay must satisfy 0 <= min <= max <= 60000 ms"
    );
    ensure!(
        (1..=256).contains(&request.coordinates.len()),
        "copy requires 1–256 coordinates"
    );
    if let CopySource::Spot(client) = source {
        // Telegram channel IDs are physical identities, independent of aliases/accounts.
        ensure!(
            client.peer.id != target.peer.id && client.repo_id != target.repo_id,
            "source and target are the same repository or physical Telegram peer"
        );
    }
    let target_head = target.resolve_head_fresh(None)?;
    let entries = source::resolve(source, &request.coordinates)?;
    let mut selections = Vec::new();
    for entry in &entries {
        let old = target_head.snapshot.entries.iter().find(|old| {
            old.group == entry.group && old.name == entry.name && old.version == entry.version
        });
        ensure!(
            request.replace || old.is_none_or(|old| old.content_sha256 == entry.content_sha256),
            "destination coordinate conflicts without replace: {}",
            entry.coordinate()
        );
        selections.push(CopySelection {
            coordinate: entry.coordinate(),
            content_sha256: entry.content_sha256.clone(),
            target_content_sha256: old.map(|old| old.content_sha256.clone()),
        });
    }
    let covers = tempfile::tempdir()?;
    let mut stages = Vec::new();
    let mut items = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let (stage, cover) = source::fetch(settings, source, entry)?;
        let cover_path = cover
            .map(|bytes| -> Result<_> {
                let path = covers.path().join(format!("{index}.png"));
                // PNG normalization preserves ancillary chunks. Decode to pixels and
                // freshly encode so a cached carrier cannot retain source VBSP payloads.
                let preview = wire::decode_preview_rgba(&bytes, 4096, 4096)?;
                let image =
                    image::RgbaImage::from_raw(preview.width, preview.height, preview.pixels)
                        .ok_or_else(|| anyhow::anyhow!("invalid source cover dimensions"))?;
                image.save_with_format(&path, image::ImageFormat::Png)?;
                Ok(path)
            })
            .transpose()?;
        publish::package_caption(&entry.coordinate(), entry.description.as_deref(), None)?;
        items.push(BatchPublishItem {
            package_dir: stage.root().into(),
            filename: None,
            custom_cover_png: cover_path,
            description: entry.description.clone(),
            entities: Vec::new(),
            replace: request.replace,
            delete_old: request.delete_old,
            zip: false,
        });
        stages.push(stage);
    }
    source::check_source(source, &entries)?;
    Ok(PreparedCopy {
        source: match source {
            CopySource::Spot(client) => client.registry_name.clone(),
            CopySource::Directory { label, .. } => (*label).into(),
        },
        source_identity: match source {
            CopySource::Spot(client) => Some(CopyIdentity::from_client(client)),
            CopySource::Directory { .. } => None,
        },
        target_identity: CopyIdentity::from_client(target),
        selections,
        stages,
        covers,
        request: BatchPublishRequest {
            repo_id: target.repo_id.clone(),
            peer_id: target.peer.id.clone(),
            items,
            new_meta: request.new_meta,
            delay_min_ms: request.delay_min_ms,
            delay_max_ms: request.delay_max_ms,
            max_chunk_plaintext: 1024 * 1024,
        },
    })
}

/// Recheck the reviewed target baseline before using only its account and key.
pub fn copy_prepared_packages(
    prepared: PreparedCopy,
    target: &SpotCatalogClient,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<CopyPackagesOutcome> {
    ensure!(!offline && !target.offline, "offline writes are forbidden");
    ensure!(
        prepared.target_identity == CopyIdentity::from_client(target),
        "target identity changed"
    );
    let head = target.resolve_head_fresh(None)?;
    for selection in &prepared.selections {
        let current = head.snapshot.entries.iter().find(|entry| {
            format!("{}/{}@{}", entry.group, entry.name, entry.version) == selection.coordinate
        });
        ensure!(
            current.map(|entry| &entry.content_sha256) == selection.target_content_sha256.as_ref(),
            "destination selection changed; review again: {}",
            selection.coordinate
        );
    }
    transport.bind_account_session(&target.account.session, &target.account.account_id)?;
    let PreparedCopy {
        source,
        target_identity,
        stages,
        covers,
        request,
        ..
    } = prepared;
    let _retained = (stages, covers);
    let outcome = publish::publish_batch_with_repo_label(
        &target.account,
        &target.storage,
        &target.key,
        &request,
        false,
        transport,
        Some(&target.repo_context()),
    )?;
    let (skipped, copied) = outcome
        .succeeded
        .into_iter()
        .partition(|item| item.idempotent_noop);
    Ok(CopyPackagesOutcome {
        source,
        target: target_identity.alias,
        copied,
        skipped,
        failed: outcome.failed,
        meta_generation: outcome.meta_generation,
        deleted_old_msg_ids: outcome.deleted_old_msg_ids,
        cleanup_errors: outcome.cleanup_errors,
    })
}

pub fn copy_packages_between_repos(
    settings: &Path,
    source: &CopySource<'_>,
    target: &SpotCatalogClient,
    request: &CopyPackagesRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<CopyPackagesOutcome> {
    let prepared = prepare_copy_packages(settings, source, target, request, offline)?;
    copy_prepared_packages(prepared, target, offline, transport)
}
