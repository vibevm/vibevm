//! Shared Spot catalog/resolve/install/lock-replay backend (`PROP-086#SPOT-RESOLVE`,
//! `PROP-087#WIRE-PACKAGE`).
//!
//! Resolves packages against the complete verified META snapshot (including older
//! versions outside the configured `depth` history window), verifies staging & canonical
//! `content_sha256`, supports immutable non-secret lockfile replay, and keeps offline
//! replay strictly local with zero login or network calls.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE");

use crate::spot::progress::{self, Phase};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_core::spot::SpotTransportKind;

use crate::spot::accounts::{AccountManager, PinnedAccount, SpotStorageLayout};
use crate::spot::peers::{
    JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, VerifiedHead, connect_peer,
    fetch_publication_parts, parse_telegram_target, resolve_head,
};
use crate::spot::resolve::{
    AllowAllRedirectPolicy, RedirectSourcePolicy, SameRepoTelegramHandler, SpotRedirectDispatcher,
    WalkBudgets,
};
use crate::spot::route::{RedirectLimits, RedirectResolver, SpotRouteError, resolve_spot_route};
use crate::spot::transport::{PeerId, PeerInfo, PeerKind, TelegramTransport};
use crate::spot::wire::{SpotKey, SpotMetaEntry, SpotProtection, extract_verified_package};

use super::SpotCatalogError;

/// Non-secret immutable lock identity for a Spot-installed package.
/// Never carries private invites, repo keys, Telegram sessions, or per-account msg IDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotLockRecord {
    pub source_locator: String,
    pub repo_id: String,
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
}

impl SpotLockRecord {
    pub fn verify_matches(&self, fetched: &SpotFetchedPackage) -> Result<(), SpotCatalogError> {
        if fetched.repo_id != self.repo_id {
            return Err(SpotCatalogError::LockMismatch {
                group: self.group.clone(),
                name: self.name.clone(),
                version: self.version.clone(),
                expected: self.repo_id.clone(),
                actual: fetched.repo_id.clone(),
            });
        }
        if fetched.content_sha256 != self.content_sha256 {
            return Err(SpotCatalogError::LockMismatch {
                group: self.group.clone(),
                name: self.name.clone(),
                version: self.version.clone(),
                expected: self.content_sha256.clone(),
                actual: fetched.content_sha256.clone(),
            });
        }
        Ok(())
    }
}

/// Verified package archive resolved from a Spot repository.
#[derive(Debug, Clone)]
pub struct SpotFetchedPackage {
    pub repo_id: String,
    pub entry: SpotMetaEntry,
    pub archive_bytes: Vec<u8>,
    pub content_sha256: String,
    pub lock_record: SpotLockRecord,
    pub from_cache: bool,
    pub hops_followed: usize,
}

/// Verified package materialized into a target directory after private staging verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotMaterializedPackage {
    pub content_sha256: String,
    pub file_count: usize,
}

/// Stateful Spot catalog & package fetch client bound to one configured `[[registry]]` entry.
pub struct SpotCatalogClient {
    pub data_endpoint: Option<vibe_core::spot::SpotEndpointDecl>,
    pub settings_dir: std::path::PathBuf,
    pub(super) torrent_session_override:
        Option<crate::spot::torrent::engine::TorrentSessionOverrides>,
    pub registry_name: String,
    pub source_locator: String,
    pub repo_id: String,
    pub configured_depth: Option<u32>,
    pub account: PinnedAccount,
    pub peer: PeerInfo,
    pub key: SpotProtection,
    pub storage: SpotStorageLayout,
    pub offline: bool,
    pub(super) transport: Arc<dyn TelegramTransport>,
    pub(super) head_cache: std::sync::Mutex<Option<VerifiedHead>>,
}

use self::route_resolver::NoNetworkRedirectResolver;
#[path = "route_resolver.rs"]
mod route_resolver;

struct NonInteractiveConsent;
impl JoinConsentPrompt for NonInteractiveConsent {
    fn confirm_join(
        &mut self,
        _title: &str,
        _kind: PeerKind,
    ) -> Result<bool, crate::spot::peers::SpotPeerError> {
        Ok(false)
    }
}

impl SpotCatalogClient {
    pub fn with_torrent_session_overrides(
        mut self,
        overrides: crate::spot::torrent::engine::TorrentSessionOverrides,
    ) -> Self {
        self.torrent_session_override = Some(overrides);
        self
    }
    pub fn chat_label(&self) -> Option<String> {
        progress::peer_display_name(&self.peer.title, self.peer.username.as_deref())
    }
    pub fn repo_context(&self) -> progress::RepoContext {
        progress::RepoContext::new(
            &self.registry_name,
            &self.peer.title,
            self.peer.username.as_deref(),
        )
    }
    /// Open a Spot catalog client from a declared `[[registry]]` entry + local settings dir.
    ///
    /// Resolves the 2x2 endpoint matrix BEFORE any login/network call, loads the local
    /// decryption key from `private/keys/`, pins the Telegram account for the operation,
    /// and resolves the enrolled peer (or cached peer when `offline == true`).
    pub fn open(
        reg: &RegistrySection,
        settings_dir: &Path,
        transport: Arc<dyn TelegramTransport>,
        offline: bool,
        known_peer_id: Option<PeerId>,
    ) -> Result<Self, SpotCatalogError> {
        if reg.r#type != Some(RegistryType::Spot) {
            return Err(SpotCatalogError::InvalidRegistryConfig {
                name: reg.name.clone(),
            });
        }
        progress::emit(Phase::OpenRepo(progress::safe_label(&reg.name)));
        let spot = reg
            .spot
            .as_ref()
            .ok_or_else(|| SpotCatalogError::InvalidRegistryConfig {
                name: reg.name.clone(),
            })?;
        let accounts = AccountManager::for_transport(settings_dir, transport.as_ref());
        let invalid = || SpotCatalogError::InvalidRegistryConfig {
            name: reg.name.clone(),
        };
        if spot.carrier.is_some() && spot.key_ref.is_some() {
            return Err(invalid());
        }
        let (repo_id, key, invite) = if let Some(reference) = spot.key_ref.as_deref() {
            let record = accounts.load_repo_key(reference)?;
            if spot
                .repo_id
                .as_ref()
                .is_some_and(|id| id != &record.repo_id)
            {
                return Err(invalid());
            }
            (
                record.repo_id,
                SpotProtection::Encrypted(SpotKey::from_base64(&record.key_b64.0)?),
                record.invite.map(|i| i.0),
            )
        } else {
            let id = spot.repo_id.clone().ok_or_else(invalid)?;
            let locator = spot
                .registry
                .url
                .as_deref()
                .filter(|url| crate::spot::is_spot_locator(url));
            let invite = if let Some(locator) = locator {
                if crate::spot::strip_spot_telegram_locator(locator) != Some(id.as_str()) {
                    return Err(invalid());
                }
                Some(accounts.layout().plain_invite(&reg.name, &id)?)
            } else {
                None
            };
            (
                id,
                if spot.carrier.is_some() {
                    SpotProtection::Raw
                } else {
                    SpotProtection::Plain
                },
                invite,
            )
        };
        let mut effective_spot = spot.clone();
        if let Some(invite) = invite
            && effective_spot
                .registry
                .url
                .as_deref()
                .is_some_and(crate::spot::is_spot_locator)
        {
            effective_spot.registry.url = Some(invite.clone());
            if let Some(data) = &mut effective_spot.data
                && data
                    .url
                    .as_deref()
                    .is_some_and(crate::spot::is_spot_locator)
            {
                data.url = Some(invite.clone());
            }
        }
        let _resolved_route = resolve_spot_route(
            &effective_spot,
            None,
            &NoNetworkRedirectResolver,
            RedirectLimits::default(),
        )?;
        let effective_url = effective_spot.registry.url.as_deref().ok_or_else(|| {
            SpotCatalogError::InvalidRegistryConfig {
                name: reg.name.clone(),
            }
        })?;

        // Never store a private invite URL in the non-secret source_locator!
        let source_locator = crate::spot::spot_telegram_locator(&repo_id);
        let account = accounts.resolve_account_for_op(spot.account.as_deref())?;
        if !offline {
            transport.bind_account_session(&account.session, &account.account_id)?;
        }
        let storage = accounts.layout().clone();

        let peer = if offline {
            let pid = known_peer_id.ok_or(SpotCatalogError::OfflineCacheMiss)?;
            // Offline: resolve cached peer info from cached head with ZERO network calls.
            let cached_head = resolve_head(
                &account,
                &pid,
                &repo_id,
                &key,
                Some(&storage),
                None,
                true,
                transport.as_ref(),
            )?;
            cached_head.peer
        } else if let Some(pid) = known_peer_id {
            transport.get_peer_info(&account.session, &pid)?
        } else {
            let target = parse_telegram_target(effective_url)?;
            let mut consent = NonInteractiveConsent;
            match connect_peer(
                &account,
                &target,
                &PeerConnectOptions {
                    expected_peer_id: None,
                    interactive: false,
                    offline: false,
                },
                &mut consent,
                transport.as_ref(),
            )? {
                PeerConnectOutcome::Connected { peer, .. } => peer,
                PeerConnectOutcome::PendingApproval => {
                    return Err(SpotCatalogError::Peer(
                        crate::spot::peers::SpotPeerError::InvitePendingApproval,
                    ));
                }
            }
        };

        if let Some(chat) = progress::peer_display_name(&peer.title, peer.username.as_deref()) {
            progress::emit(Phase::ConnectedChat {
                repo: Some(progress::safe_label(&reg.name)),
                chat,
            });
        }
        Ok(Self {
            data_endpoint: spot.data.clone(),
            settings_dir: settings_dir.to_path_buf(),
            torrent_session_override: None,
            head_cache: Default::default(),
            registry_name: reg.name.clone(),
            source_locator,
            repo_id,
            configured_depth: spot.depth,
            account,
            peer,
            key,
            storage,
            offline,
            transport,
        })
    }

    /// List all versions of `(group, name)` from the complete verified META snapshot.
    pub fn list_versions(
        &self,
        group: &str,
        name: &str,
    ) -> Result<Vec<semver::Version>, SpotCatalogError> {
        let head = self.resolve_head(None)?;
        let mut versions: Vec<semver::Version> = head
            .snapshot
            .entries
            .iter()
            .filter(|e| e.group == group && e.name == name)
            .filter_map(|e| semver::Version::parse(&e.version).ok())
            .collect();
        versions.sort();
        Ok(versions)
    }

    /// Search all entries in the complete verified META snapshot.
    pub fn search(&self, query: &str) -> Result<Vec<SpotMetaEntry>, SpotCatalogError> {
        let head = self.resolve_head(None)?;
        Ok(Self::search_entries(head.snapshot.entries, query))
    }
    /// Match an already verified index without fetching package documents.
    pub fn search_entries(entries: Vec<SpotMetaEntry>, query: &str) -> Vec<SpotMetaEntry> {
        let q = query.trim().to_lowercase();
        entries
            .into_iter()
            .filter(|e| {
                q.is_empty()
                    || format!("{}/{}", e.group, e.name)
                        .to_lowercase()
                        .contains(&q)
                    || e.description
                        .as_ref()
                        .is_some_and(|s| s.to_lowercase().contains(&q))
            })
            .collect()
    }

    /// Resolve and verify one exact `(group, name, version)` coordinate (including older
    /// versions outside the configured `depth` window), following redirect chains and
    /// optionally checking an immutable `SpotLockRecord` digest.
    pub fn fetch_package(
        &self,
        group: &str,
        name: &str,
        version: &str,
        lock: Option<&SpotLockRecord>,
        budgets: &WalkBudgets,
        policy: &dyn RedirectSourcePolicy,
    ) -> Result<SpotFetchedPackage, SpotCatalogError> {
        let head = self.resolve_head(None)?;
        let entry = head
            .snapshot
            .entries
            .into_iter()
            .find(|e| e.group == group && e.name == name && e.version == version)
            .ok_or_else(|| SpotCatalogError::PackageNotFound {
                repo_id: self.repo_id.clone(),
                group: group.to_string(),
                name: name.to_string(),
                version: version.to_string(),
            })?;

        if let Some(lock_rec) = lock {
            if lock_rec.repo_id != self.repo_id {
                return Err(SpotCatalogError::LockMismatch {
                    group: group.to_string(),
                    name: name.to_string(),
                    version: version.to_string(),
                    expected: lock_rec.repo_id.clone(),
                    actual: self.repo_id.clone(),
                });
            }
            if lock_rec.content_sha256 != entry.content_sha256 {
                return Err(SpotCatalogError::LockMismatch {
                    group: group.to_string(),
                    name: name.to_string(),
                    version: version.to_string(),
                    expected: lock_rec.content_sha256.clone(),
                    actual: entry.content_sha256.clone(),
                });
            }
        }

        // Check verified package cache first (serves offline replay with 0 network calls!).
        if self.key.is_raw() {
            return self.fetch_raw(entry, lock);
        }
        let prefix = match &self.key {
            SpotProtection::Raw => "raw_pkg",
            SpotProtection::Plain => "plain_pkg",
            SpotProtection::Encrypted(_) => "pkg",
        };
        let pkg_cache_file = format!("{prefix}_{}.tar.gz", entry.content_sha256);
        if let Some(cached_archive) = self.storage.read_peer_cache_file(
            &self.account.account_id,
            &self.peer.id,
            &pkg_cache_file,
        )? {
            let stage = extract_verified_package(
                &cached_archive,
                Some(&entry.group),
                Some(&entry.name),
                Some(&entry.version),
                Some(&entry.content_sha256),
            )?;
            let fetched = SpotFetchedPackage {
                repo_id: self.repo_id.clone(),
                content_sha256: stage.content_sha256().to_string(),
                lock_record: SpotLockRecord {
                    source_locator: self.source_locator.clone(),
                    repo_id: self.repo_id.clone(),
                    group: entry.group.clone(),
                    name: entry.name.clone(),
                    version: entry.version.clone(),
                    content_sha256: stage.content_sha256().to_string(),
                },
                entry,
                archive_bytes: cached_archive,
                from_cache: true,
                hops_followed: 0,
            };
            if let Some(lock_rec) = lock {
                lock_rec.verify_matches(&fetched)?;
            }
            return Ok(fetched);
        }

        if self.offline {
            return Err(SpotCatalogError::OfflineCacheMiss);
        }

        progress::emit(Phase::DownloadPackage(progress::coordinate(
            group, name, version,
        )));
        let (initial_pngs, _) = fetch_publication_parts(
            &self.account,
            &self.peer,
            &self.repo_id,
            &entry.pub_id,
            entry.part_count,
            &entry.part_locators,
            self.transport.as_ref(),
        )?;
        let slices: Vec<&[u8]> = initial_pngs.iter().map(Vec::as_slice).collect();

        let mut dispatcher = SpotRedirectDispatcher::new();
        dispatcher.register(
            SpotTransportKind::Telegram,
            SameRepoTelegramHandler {
                account: &self.account,
                peer: &self.peer,
                repo_id: &self.repo_id,
                key: &self.key,
                storage: Some(&self.storage),
                transport: self.transport.as_ref(),
            },
        );
        dispatcher.register(
            SpotTransportKind::Torrent,
            crate::spot::torrent::handler::LibrqbitTorrentHandler {
                settings_dir: self.settings_dir.clone(),
                repo_id: self.repo_id.clone(),
                key: self.key.clone(),
                extra_trackers: self.torrent_trackers(),
                session_override: self.torrent_session_override.clone(),
            },
        );
        let resolved = dispatcher.resolve_entry(
            &entry,
            &slices,
            &self.repo_id,
            &self.key,
            format!("telegram:{}:{}", self.peer.id.0, entry.pub_id),
            budgets,
            policy,
            false,
        )?;

        // Persist verified terminal archive into account+peer cache for offline replay.
        let _ = self.storage.write_peer_cache_file(
            &self.account.account_id,
            &self.peer.id,
            &pkg_cache_file,
            &resolved.archive_bytes,
        );

        let fetched = SpotFetchedPackage {
            repo_id: self.repo_id.clone(),
            lock_record: SpotLockRecord {
                source_locator: self.source_locator.clone(),
                repo_id: self.repo_id.clone(),
                group: entry.group.clone(),
                name: entry.name.clone(),
                version: entry.version.clone(),
                content_sha256: resolved.content_sha256.clone(),
            },
            entry,
            archive_bytes: resolved.archive_bytes,
            content_sha256: resolved.content_sha256,
            from_cache: false,
            hops_followed: resolved.hops_followed,
        };
        if let Some(lock_rec) = lock {
            lock_rec.verify_matches(&fetched)?;
        }
        Ok(fetched)
    }

    pub fn fetch_package_default(
        &self,
        group: &str,
        name: &str,
        version: &str,
        lock: Option<&SpotLockRecord>,
    ) -> Result<SpotFetchedPackage, SpotCatalogError> {
        self.fetch_package(
            group,
            name,
            version,
            lock,
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
        )
    }
}

/// Extract in private staging, verify manifest coordinates & canonical `content_sha256`,
/// and ONLY THEN materialize files into `dest_dir`. Failed verification leaves `dest_dir` untouched.
pub fn materialize_verified_package(
    fetched: &SpotFetchedPackage,
    dest_dir: &Path,
) -> Result<SpotMaterializedPackage, SpotCatalogError> {
    let stage = extract_verified_package(
        &fetched.archive_bytes,
        Some(&fetched.entry.group),
        Some(&fetched.entry.name),
        Some(&fetched.entry.version),
        Some(&fetched.content_sha256),
    )?;
    fs::create_dir_all(dest_dir).map_err(|e| SpotCatalogError::Io(e.to_string()))?;
    let mut file_count = 0usize;
    for entry in walkdir::WalkDir::new(stage.root()) {
        let entry = entry.map_err(|e| SpotCatalogError::Io(e.to_string()))?;
        let rel = entry
            .path()
            .strip_prefix(stage.root())
            .map_err(|e| SpotCatalogError::Io(e.to_string()))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dest_dir.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target).map_err(|e| SpotCatalogError::Io(e.to_string()))?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| SpotCatalogError::Io(e.to_string()))?;
            }
            fs::copy(entry.path(), &target).map_err(|e| SpotCatalogError::Io(e.to_string()))?;
            file_count += 1;
        }
    }
    Ok(SpotMaterializedPackage {
        content_sha256: stage.content_sha256().to_string(),
        file_count,
    })
}

#[path = "raw_backend.rs"]
mod raw_backend;
#[path = "raw_torrent.rs"]
mod raw_torrent;
