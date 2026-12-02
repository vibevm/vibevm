//! Offline-verified disaster recovery. Only package content crosses account boundaries.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RECOVERY");
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vibe_core::GlobalRegistryConfig;

use super::{
    accounts::{AccountManager, PinnedAccount},
    cache_ops::{self, MirrorEntry},
    catalog::SpotCatalogClient,
    manager::save_new_spot_entry,
    publish::{self, BatchPublishItem, BatchPublishRequest, CreateRepoRequest},
    transport::{PeerKind, TelegramTransport},
    wire::{self, SpotEntryKind, SpotKey, SpotProtection, VerifiedPackageStage},
};

#[path = "restore/warm.rs"]
mod warm;
pub use warm::{WarmReport, warm_spot_cache};

#[derive(Debug, thiserror::Error)]
#[error("Spot cache recovery: {0}")]
pub struct RestoreError(pub String);
fn err(error: impl std::fmt::Display) -> RestoreError {
    RestoreError(error.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestoreMode {
    Raw,
    Plain,
    Encrypted,
}

#[derive(Debug, Clone)]
pub struct RestoreRequest {
    pub source_cache_id: String,
    pub new_alias: String,
    pub new_title: String,
    pub target_account: String,
    pub mode: RestoreMode,
    pub chat_kind: PeerKind,
    pub handle: Option<String>,
    pub about: String,
    pub export_access_path: Option<PathBuf>,
    pub delay_min_ms: u64,
    pub delay_max_ms: u64,
    pub allow_partial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreReport {
    pub new_alias: String,
    pub new_repo_id: String,
    pub target_account: String,
    pub restored_count: usize,
    pub skipped_missing: Vec<String>,
    pub meta_generation: u64,
    pub export_access_path: Option<PathBuf>,
}

/// Private stages live until publication completes; callers cannot replace their paths.
pub struct PreparedRestore {
    request: RestoreRequest,
    stages: Vec<VerifiedPackageStage>,
    covers: tempfile::TempDir,
    items: Vec<BatchPublishItem>,
    skipped_missing: Vec<String>,
}

/// Strictly offline. Verify *every* available archive and cover before authentication,
/// repository creation, handle assignment, or any other remote mutation.
pub fn prepare_restore_from_cache(
    settings: &Path,
    registry_path: &Path,
    request: &RestoreRequest,
) -> Result<PreparedRestore, RestoreError> {
    prepare_bound_restore_from_cache(settings, registry_path, request, None)
}

/// TUI callers pin the displayed immutable repo ID and generation. An alias
/// remap or a refreshed snapshot requires a new owner submission.
pub fn prepare_bound_restore_from_cache(
    settings: &Path,
    registry_path: &Path,
    request: &RestoreRequest,
    expected: Option<(&str, u64)>,
) -> Result<PreparedRestore, RestoreError> {
    validate_request(registry_path, request)?;
    let snapshot =
        cache_ops::load_mirror_snapshot(settings, &request.source_cache_id).map_err(err)?;
    if let Some((repo_id, generation)) = expected
        && (snapshot.repo_id != repo_id || snapshot.generation != generation)
    {
        return Err(err(
            "cached source identity or generation changed; inspect and submit again",
        ));
    }
    let covers = tempfile::tempdir().map_err(err)?;
    let mut stages = Vec::new();
    let mut items = Vec::new();
    let mut skipped_missing = Vec::new();
    let mut coordinates = std::collections::BTreeSet::new();
    let mut package_writes = 0usize;
    let mut meta_budget = 1024usize;
    for entry in &snapshot.entries {
        let coordinate = coordinate(entry);
        if !coordinates.insert(coordinate.clone()) {
            return Err(err(format!("duplicate cached coordinate: {coordinate}")));
        }
        // Missing data alone may be skipped. A corrupt cache is NEVER partial success.
        let Some(bytes) =
            cache_ops::read_cached_archive(settings, &entry.content_sha256).map_err(err)?
        else {
            skipped_missing.push(coordinate);
            continue;
        };
        let stage = wire::extract_verified_package(
            &bytes,
            Some(&entry.group),
            Some(&entry.name),
            Some(&entry.version),
            Some(&entry.content_sha256),
        )
        .map_err(err)?;
        let cover = cache_ops::read_cached_cover(settings, &entry.content_sha256)
            .map_err(err)?
            .map(|bytes| {
                let png = wire::normalize_cover_to_png(&bytes).map_err(err)?;
                let path = covers.path().join(format!("{}.png", items.len()));
                std::fs::write(&path, png).map_err(err)?;
                Ok::<_, RestoreError>(path)
            })
            .transpose()?;
        // Validate descriptions before creating a repository, not in batch preparation.
        let header = format!("{}/{}@{}", entry.group, entry.name, entry.version);
        publish::package_caption(&header, entry.description.as_deref(), None).map_err(err)?;
        items.push(BatchPublishItem {
            package_dir: stage.root().into(),
            filename: None,
            custom_cover_png: cover,
            description: entry.description.clone(),
            entities: Vec::new(),
            replace: false,
            delete_old: false,
            zip: false,
        });
        let archive_len = wire::pack_package_dir(stage.root()).map_err(err)?.0.len();
        package_writes += if request.mode == RestoreMode::Raw {
            1
        } else {
            archive_len.max(1).div_ceil(1024 * 1024)
        };
        // Bound the future row, including fresh publication IDs and maximum-width locators.
        meta_budget += serde_json::to_vec(entry).map_err(err)?.len() + 1024 + package_writes * 64;
        stages.push(stage);
    }
    let meta_writes = if request.mode == RestoreMode::Raw {
        1
    } else {
        meta_budget.div_ceil(1024 * 1024)
    };
    if !items.is_empty()
        && (package_writes + meta_writes + 1 > 16
            || (items.len().saturating_sub(1) as u64).saturating_mul(request.delay_max_ms)
                >= 60_000)
    {
        return Err(err(
            "restore exceeds the existing batch approval (16 writes / 60 seconds); reduce the selection or pacing before creating a repository",
        ));
    }
    if !skipped_missing.is_empty() && !request.allow_partial {
        return Err(err(format!(
            "missing cached packages (use allow_partial explicitly): {}",
            skipped_missing.join(", ")
        )));
    }
    Ok(PreparedRestore {
        request: request.clone(),
        stages,
        covers,
        items,
        skipped_missing,
    })
}

fn coordinate(entry: &MirrorEntry) -> String {
    format!("{}/{}@{}", entry.group, entry.name, entry.version)
}

fn validate_request(registry_path: &Path, req: &RestoreRequest) -> Result<(), RestoreError> {
    if req.new_alias.is_empty()
        || req.new_alias.len() > 64
        || !req
            .new_alias
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(err("invalid new repository alias"));
    }
    let config = GlobalRegistryConfig::load_from(registry_path).map_err(err)?;
    if config
        .registries
        .iter()
        .any(|entry| entry.name == req.new_alias)
    {
        return Err(err(format!(
            "repository alias already exists: {}",
            req.new_alias
        )));
    }
    if req.new_title.trim().is_empty() || req.target_account.trim().is_empty() {
        return Err(err("title and target account must not be empty"));
    }
    if !matches!(
        req.chat_kind,
        PeerKind::PrivateChannel | PeerKind::PublicChannel | PeerKind::Supergroup
    ) {
        return Err(err("restore requires a channel or supergroup"));
    }
    if req.delay_min_ms > req.delay_max_ms || req.delay_max_ms > 60_000 {
        return Err(err(
            "restore delay must satisfy 0 <= min <= max <= 60000 ms",
        ));
    }
    if req.mode != RestoreMode::Encrypted && req.export_access_path.is_some() {
        return Err(err("only encrypted repositories have an access file"));
    }
    if let Some(path) = &req.export_access_path {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if path.file_name().is_none()
            || std::fs::symlink_metadata(path).is_ok()
            || !parent.is_dir()
            || parent
                .ancestors()
                .filter(|p| !p.as_os_str().is_empty())
                .any(|ancestor| {
                    std::fs::symlink_metadata(ancestor)
                        .map(|m| m.file_type().is_symlink())
                        .unwrap_or(true)
                })
        {
            return Err(err(
                "access export requires a new file beneath an existing non-symlink directory",
            ));
        }
    }
    if let Some(handle) = &req.handle
        && (req.chat_kind != PeerKind::PublicChannel
            || !super::transport::valid_channel_username(handle.trim_start_matches('@')))
    {
        return Err(err(
            "handle requires a public channel and a valid Telegram username",
        ));
    }
    // A restore description is fresh prose, never an old repository head marker.
    if req.about.contains("[vibe-spot:") {
        return Err(err(
            "restore about must not contain a source repository head pointer",
        ));
    }
    // Reserve room for the fresh head pointer before any create call.
    if req.about.len() > 96 {
        return Err(err(
            "restore about exceeds the conservative head-pointer budget (96 bytes)",
        ));
    }
    Ok(())
}

/// Execute an already verified restore using ONLY the target account's identity.
/// Source sessions, keys, private invites and Telegram locators are never read.
pub fn restore_prepared_repo(
    accounts: &AccountManager,
    account: &PinnedAccount,
    registry_path: &Path,
    prepared: PreparedRestore,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<RestoreReport, RestoreError> {
    if offline {
        return Err(err("offline writes are forbidden"));
    }
    let PreparedRestore {
        request,
        stages,
        covers,
        items,
        skipped_missing,
    } = prepared;
    validate_request(registry_path, &request)?;
    let pinned = accounts
        .resolve_account_for_op(Some(&request.target_account))
        .map_err(err)?;
    if pinned.account_id != account.account_id || pinned.session.0 != account.session.0 {
        return Err(err("target account changed after preflight"));
    }
    transport
        .bind_account_session(&account.session, &account.account_id)
        .map_err(err)?;
    // Stages and covers are retained through the complete batch operation.
    let _retained = (stages, covers);
    let create = CreateRepoRequest {
        data_endpoint: None,
        alias: request.new_alias.clone(),
        title: request.new_title.clone(),
        kind: request.chat_kind,
        initial_about: request.about.clone(),
        repo_id: None,
        op_id: None,
        export_access_to: request.export_access_path.clone(),
    };
    let mut created = match request.mode {
        RestoreMode::Encrypted => {
            publish::create_spot_repo(accounts, account, &create, false, transport)
        }
        mode => create.create_plain(
            accounts,
            account,
            mode == RestoreMode::Raw,
            false,
            transport,
        ),
    }
    .map_err(err)?;
    if let Some(spot) = created.registry_entry.spot.as_mut() {
        spot.account = Some(request.target_account.clone());
    }
    // Preserve recoverability even when later handle assignment or batch upload fails.
    save_new_spot_entry(registry_path, created.registry_entry.clone()).map_err(err)?;
    if let Some(handle) = &request.handle {
        transport
            .set_channel_username(
                &account.session,
                &created.peer.id,
                handle.trim_start_matches('@'),
            )
            .map_err(err)?;
        if request.mode != RestoreMode::Encrypted {
            super::manager::update_spot_local_entry(
                registry_path,
                &request.new_alias,
                &super::manager::SpotRepoLocalPatch {
                    registry: Some(vibe_core::spot::SpotEndpointDecl {
                        r#type: Some(vibe_core::spot::SpotTransportKind::Telegram),
                        url: Some(format!(
                            "https://t.me/{}",
                            handle.trim_start_matches('@').to_ascii_lowercase()
                        )),
                    }),
                    ..Default::default()
                },
            )
            .map_err(err)?;
        }
    }
    let key = match request.mode {
        RestoreMode::Raw => SpotProtection::Raw,
        RestoreMode::Plain => SpotProtection::Plain,
        RestoreMode::Encrypted => {
            let record = accounts.load_repo_key(&created.key_ref).map_err(err)?;
            SpotProtection::Encrypted(SpotKey::from_base64(&record.key_b64.0).map_err(err)?)
        }
    };
    let (restored_count, meta_generation) = if items.is_empty() {
        (0, 0)
    } else {
        let batch = BatchPublishRequest {
            repo_id: created.repo_id.clone(),
            peer_id: created.peer.id.clone(),
            items,
            new_meta: false,
            delay_min_ms: request.delay_min_ms,
            delay_max_ms: request.delay_max_ms,
            max_chunk_plaintext: 1024 * 1024,
        };
        let outcome =
            publish::publish_batch(account, accounts.layout(), key, &batch, false, transport)
                .map_err(err)?;
        if !outcome.failed.is_empty() {
            return Err(err(format!(
                "restore incomplete in enrolled repository {}: {} indexed, {} failed",
                request.new_alias,
                outcome.succeeded.len(),
                outcome.failed.len()
            )));
        }
        (outcome.succeeded.len(), outcome.meta_generation)
    };
    Ok(RestoreReport {
        new_alias: request.new_alias,
        new_repo_id: created.repo_id,
        target_account: request.target_account,
        restored_count,
        skipped_missing,
        meta_generation,
        export_access_path: created.exported_access_path,
    })
}

/// One-call core entry point; all cache validation precedes any Telegram mutation.
pub fn restore_repo_from_cache(
    settings: &Path,
    registry_path: &Path,
    request: &RestoreRequest,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<RestoreReport, RestoreError> {
    let prepared = prepare_restore_from_cache(settings, registry_path, request)?;
    let accounts = AccountManager::for_transport(settings, transport);
    let account = accounts
        .resolve_account_for_op(Some(&request.target_account))
        .map_err(err)?;
    restore_prepared_repo(
        &accounts,
        &account,
        registry_path,
        prepared,
        offline,
        transport,
    )
}

#[cfg(test)]
#[path = "restore/tests.rs"]
mod tests;
