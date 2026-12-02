//! Typed redirect-chain dispatcher with cycle detection, hop/byte/time budgets,
//! source policy, offline cache-only traversal, and credential isolation
//! (`PROP-087#WIRE-REDIRECT`, `#WIRE-WALK`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-WALK");

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use vibe_core::spot::SpotTransportKind;

use crate::spot::accounts::{PinnedAccount, SpotStorageLayout};
use crate::spot::peers::fetch_publication_parts;
use crate::spot::transport::{PeerInfo, TelegramTransport};
use crate::spot::wire::{
    SpotKey, SpotMetaEntry, SpotProtection, SpotRedirectPayload, extract_verified_package,
};

use super::SpotResolveError;
use super::kind::{DecodedSpotMessage, decode_and_classify_publication};

/// Separate traversal budgets for redirect chains (independent of catalog `depth=20`).
#[derive(Debug, Clone, Copy)]
pub struct WalkBudgets {
    pub max_hops: usize,
    pub max_total_bytes: usize,
    pub max_duration: Duration,
}

impl Default for WalkBudgets {
    fn default() -> Self {
        Self {
            max_hops: 8,
            max_total_bytes: 256 * 1024 * 1024,
            max_duration: Duration::from_secs(30),
        }
    }
}

/// Policy gate evaluated BEFORE fetching each redirect hop.
///
/// ```
/// use vibe_core::spot::SpotTransportKind;
/// use vibe_registry::spot::resolve::{AllowAllRedirectPolicy, RedirectSourcePolicy};
///
/// let policy = AllowAllRedirectPolicy;
/// assert!(policy.check_target(SpotTransportKind::Telegram, "tg:peer/1", 1).is_ok());
/// ```
pub trait RedirectSourcePolicy {
    fn check_target(
        &self,
        target_type: SpotTransportKind,
        canonical_target: &str,
        hop: usize,
    ) -> Result<(), SpotResolveError>;
}

/// Default permissive policy used when no tighter source policy is configured.
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowAllRedirectPolicy;

impl RedirectSourcePolicy for AllowAllRedirectPolicy {
    fn check_target(
        &self,
        _target_type: SpotTransportKind,
        _canonical_target: &str,
        _hop: usize,
    ) -> Result<(), SpotResolveError> {
        Ok(())
    }
}

/// Credential-free fetch request handed to a typed target handler.
///
/// Repo keys and Telegram account sessions are NEVER carried here, so they
/// cannot leak to an arbitrary external redirect destination.
#[derive(Debug, Clone)]
pub struct TargetFetchRequest<'a> {
    pub torrent_bytes: Option<&'a [u8]>,
    pub target_type: SpotTransportKind,
    pub locator: &'a str,
    pub target_pub_id: Option<&'a str>,
    pub expected_doc_sha256: &'a str,
    pub expected_content_sha256: &'a str,
    pub hop: usize,
    pub offline: bool,
}

/// Authenticated result returned by one target handler for one hop.
#[derive(Debug, Clone)]
pub enum TargetFetchOutcome {
    Redirect {
        next: SpotRedirectPayload,
        actual_doc_sha256: String,
        bytes_fetched: usize,
    },
    TerminalPackage {
        archive_bytes: Vec<u8>,
        actual_doc_sha256: String,
        bytes_fetched: usize,
    },
    TerminalMeta,
}

/// Pluggable library-level handler for one redirect target kind.
///
/// Adding a future handler (e.g. Torrent) plugs into `SpotRedirectDispatcher`
/// without modifying META parsing or the Telegram reader core.
///
/// ```
/// use vibe_registry::spot::resolve::{SpotResolveError, SpotTargetHandler, TargetFetchOutcome, TargetFetchRequest};
///
/// struct StubHandler;
/// impl SpotTargetHandler for StubHandler {
///     fn canonical_target_id(&self, locator: &str, _pub_id: Option<&str>) -> String {
///         locator.to_owned()
///     }
///     fn fetch(&self, req: &TargetFetchRequest<'_>) -> Result<TargetFetchOutcome, SpotResolveError> {
///         Err(SpotResolveError::UnsupportedTargetType { target_type: req.target_type, hop: req.hop })
///     }
/// }
///
/// let h = StubHandler;
/// assert_eq!(h.canonical_target_id("tg:peer", None), "tg:peer");
/// ```
pub trait SpotTargetHandler: Send + Sync {
    fn canonical_target_id(&self, locator: &str, target_pub_id: Option<&str>) -> String;
    fn fetch(&self, req: &TargetFetchRequest<'_>) -> Result<TargetFetchOutcome, SpotResolveError>;
}

/// Final verified package resolved either directly or via a typed redirect chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSpotPackage {
    pub archive_bytes: Vec<u8>,
    pub content_sha256: String,
    pub final_doc_sha256: String,
    pub hops_followed: usize,
    pub total_bytes_fetched: usize,
    pub canonical_chain: Vec<String>,
}

/// Built-in default handler for `SpotTransportKind::Torrent` in 1.0.14:
/// refuses with `UnsupportedTargetType` and ZERO peer or network traffic.
struct UnsupportedTorrentHandler;

impl SpotTargetHandler for UnsupportedTorrentHandler {
    fn canonical_target_id(&self, locator: &str, _target_pub_id: Option<&str>) -> String {
        format!("torrent:{}", locator.trim().to_ascii_lowercase())
    }

    fn fetch(&self, req: &TargetFetchRequest<'_>) -> Result<TargetFetchOutcome, SpotResolveError> {
        Err(SpotResolveError::UnsupportedTargetType {
            target_type: SpotTransportKind::Torrent,
            hop: req.hop,
        })
    }
}

/// Built-in Telegram target handler scoped strictly to ONE enrolled Spot repository.
///
/// Refuses foreign Telegram peers so the source repo's key and Telegram account
/// are never forwarded to an unrelated destination.
pub struct SameRepoTelegramHandler<'a, K = SpotKey> {
    pub account: &'a PinnedAccount,
    pub peer: &'a PeerInfo,
    pub repo_id: &'a str,
    pub key: &'a K,
    pub storage: Option<&'a SpotStorageLayout>,
    pub transport: &'a dyn TelegramTransport,
}

impl<'a, K> SameRepoTelegramHandler<'a, K> {
    fn parse_same_repo_target(
        &self,
        locator: &str,
        target_pub_id: Option<&str>,
        hop: usize,
    ) -> Result<(String, u16, Vec<String>), SpotResolveError> {
        // Supported same-repo Telegram locators:
        //   "spot-tg://<peer_id>/<pub_id>?parts=<N>" (or optional "&msg=<id>")
        //   "spot-tg://same-peer/<pub_id>" (alias for the enrolled peer!)
        //   "pub:<pub_id>" (shorthand same-peer locator)
        let trimmed = locator.trim();
        let (peer_part, pub_part, query) = if let Some(rest) = trimmed.strip_prefix("spot-tg://") {
            let (path, q) = rest.split_once('?').unwrap_or((rest, ""));
            let (p, pub_id) = path
                .split_once('/')
                .ok_or(SpotResolveError::ForeignTargetBoundary { hop })?;
            (Some(p), pub_id, q)
        } else if let Some(pub_id) = trimmed.strip_prefix("pub:") {
            (None, pub_id, "")
        } else {
            return Err(SpotResolveError::ForeignTargetBoundary { hop });
        };

        if let Some(p) = peer_part
            && p != self.peer.id.0
            && p != "same-peer"
        {
            return Err(SpotResolveError::ForeignTargetBoundary { hop });
        }
        let pub_id = target_pub_id.unwrap_or(pub_part);
        if pub_id.is_empty() || (!pub_part.is_empty() && pub_part != pub_id) {
            return Err(SpotResolveError::ForeignTargetBoundary { hop });
        }
        let mut part_count: u16 = 1;
        let mut locators = Vec::new();
        for pair in query.split('&').filter(|s| !s.is_empty()) {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "parts"
                    && let Ok(n) = v.parse::<u16>()
                    && n > 0
                {
                    part_count = n;
                } else if k == "msg" {
                    locators.push(format!("msg:{v}"));
                }
            }
        }
        if locators.is_empty() {
            for idx in 0..part_count {
                locators.push(format!("pub:{pub_id}:part:{idx}"));
            }
        }
        Ok((pub_id.to_string(), part_count, locators))
    }

    fn cache_key(pub_id: &str) -> String {
        format!("pub_{pub_id}.bin")
    }
}

impl<K: Sync> SpotTargetHandler for SameRepoTelegramHandler<'_, K>
where
    for<'b> &'b K: Into<SpotProtection>,
{
    fn canonical_target_id(&self, locator: &str, target_pub_id: Option<&str>) -> String {
        if let Ok((pub_id, _, _)) = self.parse_same_repo_target(locator, target_pub_id, 0) {
            return format!("telegram:{}:{pub_id}", self.peer.id.0);
        }
        format!("telegram:{}", locator.trim())
    }

    fn fetch(&self, req: &TargetFetchRequest<'_>) -> Result<TargetFetchOutcome, SpotResolveError> {
        let (pub_id, part_count, locators) =
            self.parse_same_repo_target(req.locator, req.target_pub_id, req.hop)?;
        let base = Self::cache_key(&pub_id);
        let cache_name = match self.key.into() {
            SpotProtection::Plain => format!("plain-{base}"),
            SpotProtection::Raw => format!("raw-{base}"),
            SpotProtection::Encrypted(_) => base,
        };
        let pngs = if req.offline {
            let cached = self
                .storage
                .and_then(|s| {
                    s.read_peer_cache_file(&self.account.account_id, &self.peer.id, &cache_name)
                        .ok()
                        .flatten()
                })
                .ok_or(SpotResolveError::OfflineNetworkForbidden { hop: req.hop })?;
            serde_json::from_slice::<Vec<Vec<u8>>>(&cached)
                .map_err(|_| SpotResolveError::OfflineNetworkForbidden { hop: req.hop })?
        } else {
            let (fetched, _) = fetch_publication_parts(
                self.account,
                self.peer,
                self.repo_id,
                &pub_id,
                part_count,
                &locators,
                self.transport,
            )?;
            if let Some(storage) = self.storage
                && let Ok(serialized) = serde_json::to_vec(&fetched)
            {
                let _ = storage.write_peer_cache_file(
                    &self.account.account_id,
                    &self.peer.id,
                    &cache_name,
                    &serialized,
                );
            }
            fetched
        };

        let bytes_fetched: usize = pngs.iter().map(Vec::len).sum();
        let slices: Vec<&[u8]> = pngs.iter().map(Vec::as_slice).collect();
        match decode_and_classify_publication(
            &slices,
            self.key,
            self.repo_id,
            Some(&pub_id),
            None,
            None,
            true,
        )? {
            DecodedSpotMessage::Package {
                doc_sha256,
                archive_bytes,
                ..
            } => Ok(TargetFetchOutcome::TerminalPackage {
                archive_bytes,
                actual_doc_sha256: doc_sha256,
                bytes_fetched,
            }),
            DecodedSpotMessage::Redirect {
                doc_sha256,
                payload,
                ..
            } => Ok(TargetFetchOutcome::Redirect {
                next: payload,
                actual_doc_sha256: doc_sha256,
                bytes_fetched,
            }),
            DecodedSpotMessage::Meta { .. } => Ok(TargetFetchOutcome::TerminalMeta),
        }
    }
}

/// Library-level typed redirect dispatcher (decoupled from CLI/TUI and extensible).
pub struct SpotRedirectDispatcher<'a> {
    handlers: Vec<(SpotTransportKind, Box<dyn SpotTargetHandler + 'a>)>,
}

impl<'a> Default for SpotRedirectDispatcher<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> SpotRedirectDispatcher<'a> {
    pub fn new() -> Self {
        Self {
            handlers: vec![(
                SpotTransportKind::Torrent,
                Box::new(UnsupportedTorrentHandler),
            )],
        }
    }

    pub fn register<H: SpotTargetHandler + 'a>(&mut self, kind: SpotTransportKind, handler: H) {
        if let Some((_, slot)) = self.handlers.iter_mut().find(|(k, _)| *k == kind) {
            *slot = Box::new(handler);
        } else {
            self.handlers.push((kind, Box::new(handler)));
        }
    }

    fn handler_for(&self, kind: SpotTransportKind) -> Option<&(dyn SpotTargetHandler + 'a)> {
        self.handlers
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, h)| h.as_ref())
    }

    /// Resolve a catalog `SpotMetaEntry` by FIRST fetching its initial publication via
    /// the repo's data transport, authenticating its inner kind, and following any typed
    /// redirect chain until a verified terminal package is produced.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_entry(
        &self,
        entry: &SpotMetaEntry,
        initial_png_parts: &[&[u8]],
        repo_id: &str,
        key: impl Into<SpotProtection>,
        initial_canonical_id: String,
        budgets: &WalkBudgets,
        policy: &dyn RedirectSourcePolicy,
        offline: bool,
    ) -> Result<ResolvedSpotPackage, SpotResolveError> {
        let started = Instant::now();
        let initial_bytes: usize = initial_png_parts.iter().map(|p| p.len()).sum();
        check_budgets(0, initial_bytes, started, budgets)?;

        let mut visited = BTreeSet::new();
        visited.insert(initial_canonical_id.clone());
        let mut chain = vec![initial_canonical_id];
        let mut total_bytes = initial_bytes;

        let first = decode_and_classify_publication(
            initial_png_parts,
            key,
            repo_id,
            Some(&entry.pub_id),
            None,
            Some(entry.kind),
            true,
        )?;
        if first.doc_sha256() != entry.doc_sha256 {
            return Err(SpotResolveError::DocDigestMismatch { hop: 0 });
        }

        let mut next_redirect = match first {
            DecodedSpotMessage::Package {
                doc_sha256,
                archive_bytes,
                ..
            } => {
                let verified_sha =
                    verify_terminal_package(&archive_bytes, entry, &entry.content_sha256, 0)?;
                return Ok(ResolvedSpotPackage {
                    archive_bytes,
                    content_sha256: verified_sha,
                    final_doc_sha256: doc_sha256,
                    hops_followed: 0,
                    total_bytes_fetched: total_bytes,
                    canonical_chain: chain,
                });
            }
            DecodedSpotMessage::Redirect { payload, .. } => {
                if payload.expected_content_sha256 != entry.content_sha256 {
                    return Err(SpotResolveError::ContentDigestMismatch { hop: 0 });
                }
                payload
            }
            DecodedSpotMessage::Meta { .. } => return Err(SpotResolveError::MetaInPackageSlot),
        };

        let mut hop: usize = 0;
        loop {
            hop += 1;
            if hop > budgets.max_hops {
                return Err(SpotResolveError::HopLimitExceeded {
                    max_hops: budgets.max_hops,
                });
            }
            check_budgets(hop, total_bytes, started, budgets)?;

            let handler = self.handler_for(next_redirect.target_type).ok_or(
                SpotResolveError::UnsupportedTargetType {
                    target_type: next_redirect.target_type,
                    hop,
                },
            )?;
            let canonical = handler.canonical_target_id(
                &next_redirect.target_locator,
                next_redirect.target_pub_id.as_deref(),
            );
            if !visited.insert(canonical.clone()) {
                return Err(SpotResolveError::CycleDetected {
                    canonical_target: canonical,
                    hop,
                });
            }
            policy.check_target(next_redirect.target_type, &canonical, hop)?;
            chain.push(canonical);

            let torrent = next_redirect.torrent_bytes()?;
            let req = TargetFetchRequest {
                torrent_bytes: torrent.as_deref(),
                target_type: next_redirect.target_type,
                locator: &next_redirect.target_locator,
                target_pub_id: next_redirect.target_pub_id.as_deref(),
                expected_doc_sha256: &next_redirect.expected_doc_sha256,
                expected_content_sha256: &next_redirect.expected_content_sha256,
                hop,
                offline,
            };
            let outcome = handler.fetch(&req)?;
            match outcome {
                TargetFetchOutcome::TerminalMeta => {
                    return Err(SpotResolveError::MetaInPackageSlot);
                }
                TargetFetchOutcome::Redirect {
                    next,
                    actual_doc_sha256,
                    bytes_fetched,
                } => {
                    total_bytes = total_bytes.saturating_add(bytes_fetched);
                    check_budgets(hop, total_bytes, started, budgets)?;
                    if actual_doc_sha256 != next_redirect.expected_doc_sha256 {
                        return Err(SpotResolveError::DocDigestMismatch { hop });
                    }
                    if next.expected_content_sha256 != entry.content_sha256 {
                        return Err(SpotResolveError::ContentDigestMismatch { hop });
                    }
                    next_redirect = next;
                }
                TargetFetchOutcome::TerminalPackage {
                    archive_bytes,
                    actual_doc_sha256,
                    bytes_fetched,
                } => {
                    total_bytes = total_bytes.saturating_add(bytes_fetched);
                    check_budgets(hop, total_bytes, started, budgets)?;
                    if actual_doc_sha256 != next_redirect.expected_doc_sha256 {
                        return Err(SpotResolveError::DocDigestMismatch { hop });
                    }
                    let verified_sha =
                        verify_terminal_package(&archive_bytes, entry, &entry.content_sha256, hop)?;
                    return Ok(ResolvedSpotPackage {
                        archive_bytes,
                        content_sha256: verified_sha,
                        final_doc_sha256: actual_doc_sha256,
                        hops_followed: hop,
                        total_bytes_fetched: total_bytes,
                        canonical_chain: chain,
                    });
                }
            }
        }
    }
}

fn verify_terminal_package(
    archive_bytes: &[u8],
    entry: &SpotMetaEntry,
    expected_content_sha256: &str,
    hop: usize,
) -> Result<String, SpotResolveError> {
    let stage = extract_verified_package(
        archive_bytes,
        Some(&entry.group),
        Some(&entry.name),
        Some(&entry.version),
        None,
    )?;
    if stage.content_sha256() != expected_content_sha256 {
        return Err(SpotResolveError::ContentDigestMismatch { hop });
    }
    Ok(stage.content_sha256().to_string())
}

fn check_budgets(
    hop: usize,
    total_bytes: usize,
    started: Instant,
    budgets: &WalkBudgets,
) -> Result<(), SpotResolveError> {
    let _ = hop;
    if total_bytes > budgets.max_total_bytes {
        return Err(SpotResolveError::ByteBudgetExceeded {
            downloaded_bytes: total_bytes,
            max_bytes: budgets.max_total_bytes,
        });
    }
    let elapsed = started.elapsed();
    if elapsed > budgets.max_duration {
        return Err(SpotResolveError::TimeBudgetExceeded {
            elapsed_ms: elapsed.as_millis() as u64,
            max_ms: budgets.max_duration.as_millis() as u64,
        });
    }
    Ok(())
}
