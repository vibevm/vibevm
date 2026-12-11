//! Canonical Telegram message coordinates. Chat invitations are not package identities.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE");
use super::peers::TelegramTarget;

/// One message in a public or already-joined Telegram channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramMessageLink {
    pub target: TelegramTarget,
    pub msg_id: u64,
    pub canonical_url: String,
}

/// Parse an ordinary message share link without contacting Telegram.
///
/// ```
/// use vibe_registry::spot::share_link::parse_telegram_message_link;
/// let msg = parse_telegram_message_link("telegram.me/Team/7/42?single") .unwrap();
/// assert_eq!(msg.canonical_url, "https://t.me/team/42");
/// assert!(parse_telegram_message_link("https://t.me/+invite").is_none());
/// ```
pub fn parse_telegram_message_link(raw: &str) -> Option<TelegramMessageLink> {
    let normalized = crate::spot::normalize_social_spot_url(raw);
    let raw = normalized.as_deref().unwrap_or(raw);
    // Do not let URL normalization erase explicit default ports, userinfo,
    // backslashes, or dot-segments before authority/path validation.
    if raw
        .bytes()
        .any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || b == b'\\')
    {
        return None;
    }
    let raw = raw.strip_prefix("https://").unwrap_or(raw);
    let (host, rest) = raw.split_once('/')?;
    if !host.eq_ignore_ascii_case("t.me") && !host.eq_ignore_ascii_case("telegram.me") {
        return None;
    }
    let path = rest.split(['?', '#']).next()?;
    let mut segments = path.split('/');
    let first = segments.next()?;
    let (target, prefix) = if first == "c" {
        let id = i64::try_from(number(segments.next()?)?).ok()?;
        (TelegramTarget::PrivateChannelId(id), format!("c/{id}"))
    } else {
        if first.is_empty()
            || first.len() > 32
            || !first
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || !first.as_bytes()[0].is_ascii_alphabetic()
        {
            return None;
        }
        let user = first.to_ascii_lowercase();
        if matches!(
            user.as_str(),
            "joinchat"
                | "share"
                | "proxy"
                | "socks"
                | "login"
                | "s"
                | "addstickers"
                | "addemoji"
                | "addlist"
                | "boost"
                | "invoice"
                | "c"
        ) {
            return None;
        }
        (TelegramTarget::PublicUsername(user.clone()), user)
    };
    let first_id = number(segments.next()?)?;
    let msg_id = match segments.next() {
        Some(last) => number(last)?,
        None => first_id,
    };
    if segments.next().is_some() {
        return None;
    }
    Some(TelegramMessageLink {
        target,
        msg_id,
        canonical_url: format!("https://t.me/{prefix}/{msg_id}"),
    })
}

fn number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok().filter(|&n| n != 0)
}

impl TelegramMessageLink {
    /// Explain why an installed single-message pin cannot discover a newer version.
    pub fn no_update_channel(&self, coordinate: &str) -> String {
        format!(
            "{coordinate} was installed from a pinned Telegram message ({}) and has no update channel; install a newer message link directly or add a Spot repository instead",
            self.canonical_url
        )
    }
}

use super::catalog::SpotCatalogError;
use super::transport::{DocumentMeta, PeerId, SessionToken, TelegramTransport};
use super::wire::{
    MAX_ENCRYPTED_TOTAL_BYTES, MAX_PART_PNG_BYTES, SpotWireError, VbspHeader, inspect_png_header,
};
use std::collections::{BTreeMap, BTreeSet};

/// Bounded collection anchored to the selected message, not to its account-local part index alone.
struct Parts<'a> {
    session: &'a SessionToken,
    peer: &'a PeerId,
    transport: &'a dyn TelegramTransport,
    header: &'a VbspHeader,
    by_index: BTreeMap<u16, Vec<u8>>,
    visited: BTreeSet<u64>,
    downloaded: usize,
}
impl Parts<'_> {
    fn complete(&self) -> bool {
        self.by_index.len() == usize::from(self.header.part_count)
    }
    fn collect(&mut self, id: u64, doc: &DocumentMeta) -> Result<(), SpotCatalogError> {
        if !self.visited.insert(id) || doc.size_bytes > MAX_PART_PNG_BYTES {
            return Ok(());
        }
        if doc.size_bytes > MAX_ENCRYPTED_TOTAL_BYTES.saturating_sub(self.downloaded) {
            return Err(SpotWireError::LimitExceeded("multipart download budget").into());
        }
        let bytes = self
            .transport
            .download_document(self.session, self.peer, &doc.doc_id)?;
        self.downloaded = self.downloaded.saturating_add(bytes.len());
        if self.downloaded > MAX_ENCRYPTED_TOTAL_BYTES {
            return Err(SpotWireError::LimitExceeded("multipart download budget").into());
        }
        let Ok(summary) = inspect_png_header(&bytes) else {
            return Ok(());
        };
        let h = summary.header;
        if h.repo_id != self.header.repo_id || h.pub_id != self.header.pub_id {
            return Ok(());
        }
        if h.suite != self.header.suite
            || h.kind != self.header.kind
            || h.part_count != self.header.part_count
        {
            return Err(SpotWireError::Multipart("mixed metadata in linked publication").into());
        }
        match self.by_index.entry(h.part_index) {
            std::collections::btree_map::Entry::Occupied(e) if e.get() != &bytes => {
                Err(SpotWireError::Multipart("conflicting linked publication parts").into())
            }
            std::collections::btree_map::Entry::Occupied(_) => Ok(()),
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(bytes);
                Ok(())
            }
        }
    }
    fn nearby(mut self, id: u64) -> Result<Vec<Vec<u8>>, SpotCatalogError> {
        let start = id.saturating_sub(u64::from(self.header.part_index));
        for offset in 0..self.header.part_count {
            if self.complete() {
                break;
            }
            let Some(mid) = start.checked_add(u64::from(offset)) else {
                break;
            };
            if mid == 0 || self.visited.contains(&mid) {
                continue;
            }
            if let Some(msg) = self
                .transport
                .get_message_by_id(self.session, self.peer, mid)?
                && msg.local_msg_id == mid
                && let Some(doc) = msg.document
            {
                self.collect(mid, &doc)?;
            }
        }
        if !self.complete() {
            let page = self.transport.get_history_page(
                self.session,
                self.peer,
                Some(id.saturating_add(33)),
                64,
            )?;
            for msg in page.messages.iter().take(64) {
                if self.complete() {
                    break;
                }
                if let Some(doc) = &msg.document {
                    self.collect(msg.local_msg_id, doc)?;
                }
            }
        }
        if !self.complete() {
            return Err(SpotWireError::Multipart(
                "missing parts near the selected Telegram message",
            )
            .into());
        }
        Ok(self.by_index.into_values().collect())
    }
}

use super::accounts::AccountManager;
use super::wire::{
    PNG_SIGNATURE, SpotDocumentKind, SpotKey, SpotProtection, VBSP_SUITE_CHACHA20_POLY1305,
    VBSP_SUITE_PLAIN, VerifiedPackageStage, decode_document_parts, extract_verified_package,
};
use std::path::Path;
use vibe_core::manifest::Manifest;

/// An isolated package tree; its lifetime ends when the verified stage is dropped.
pub struct FetchedMessagePackage {
    pub archive_sha256: String,
    pub stage: VerifiedPackageStage,
    pub manifest: Manifest,
    pub canonical_url: String,
}
/// Read a single linked document. An attachment is data: nothing in this function executes it.
pub fn fetch_package_from_message_link(
    link: &TelegramMessageLink,
    settings_dir: &Path,
    requested_account: Option<&str>,
    access_file: Option<&Path>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<FetchedMessagePackage, SpotCatalogError> {
    let source = access_file
        .map(|p| {
            p.to_str()
                .ok_or(SpotWireError::InvalidPayload("invalid access source"))
        })
        .transpose()?;
    fetch_package_with_access_source(
        link,
        settings_dir,
        requested_account,
        source,
        offline,
        transport,
    )
}
/// Fetch with either a local access file or a linked access document.
pub fn fetch_package_with_access_source(
    link: &TelegramMessageLink,
    settings_dir: &Path,
    requested_account: Option<&str>,
    access_file: Option<&str>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<FetchedMessagePackage, SpotCatalogError> {
    if offline {
        return Err(SpotCatalogError::OfflineCacheMiss);
    }
    // Public callers can construct the fields separately; never fetch one peer and record another.
    if parse_telegram_message_link(&link.canonical_url).as_ref() != Some(link) {
        return Err(SpotWireError::InvalidPayload("inconsistent Telegram message link").into());
    }
    let accounts = AccountManager::for_transport(settings_dir, transport);
    let account = accounts.resolve_account_for_op(requested_account)?;
    transport.bind_account_session(&account.session, &account.account_id)?;
    let session = &account.session;
    let peer = match &link.target {
        TelegramTarget::PublicUsername(name) => transport.resolve_public_peer(session, name)?,
        TelegramTarget::PrivateChannelId(id) => transport.resolve_channel_by_id(session, *id)?,
        _ => return Err(SpotWireError::InvalidPayload("not a Telegram message target").into()),
    };
    if !peer.kind.is_supported_for_spot() {
        return Err(SpotWireError::InvalidPayload("unsupported Telegram message peer").into());
    }
    let doc = transport
        .get_message_by_id(session, &peer.id, link.msg_id)?
        .filter(|m| m.local_msg_id == link.msg_id)
        .and_then(|m| m.document)
        .ok_or(SpotWireError::InvalidPayload(
            "Telegram message not found or has no attached document",
        ))?;
    if doc.size_bytes == 0 || doc.size_bytes > MAX_ENCRYPTED_TOTAL_BYTES {
        return Err(
            SpotWireError::LimitExceeded("linked attachment missing size or too large").into(),
        );
    }
    let bytes = transport.download_document(session, &peer.id, &doc.doc_id)?;
    if bytes.len() != doc.size_bytes {
        return Err(SpotWireError::InvalidPayload("Telegram attachment size changed").into());
    }
    let archive_sha256;
    let stage = if bytes.starts_with(&PNG_SIGNATURE) {
        let h = inspect_png_header(&bytes)?.header;
        if h.kind != SpotDocumentKind::Package {
            return Err(SpotWireError::InvalidPayload(
                "linked Spot document is META or a redirect, not a package",
            )
            .into());
        }
        let explicit = if let Some(path) = access_file {
            let access = super::access_source::load_access_file_from_source(
                path, session, offline, transport,
            )?;
            if access.repo_id != h.repo_id {
                return Err(SpotWireError::InvalidPayload(
                    "access file belongs to a different Spot repository",
                )
                .into());
            }
            let endpoint = access
                .invite
                .as_ref()
                .map(|i| i.0.as_str())
                .or(access.registry.url.as_deref())
                .ok_or(SpotWireError::InvalidKey)?;
            verify_key_peer(endpoint, &peer.id, session, transport)?;
            Some(SpotKey::from_base64(&access.key_b64.0)?)
        } else {
            None
        };
        let stored = if explicit.is_none() {
            accounts.layout().message_key(&h.repo_id)?
        } else {
            None
        };
        let protection = match h.suite {
            VBSP_SUITE_PLAIN if explicit.is_none() && stored.is_none() => SpotProtection::Plain,
            VBSP_SUITE_PLAIN => return Err(SpotWireError::AuthenticationFailed.into()),
            VBSP_SUITE_CHACHA20_POLY1305 => SpotProtection::Encrypted(match (explicit, stored) {
                (Some(key), _) => key,
                (_, Some(record)) => {
                    let url = if let Some(inv) = record.invite {
                        inv.0
                    } else {
                        let cfg = vibe_core::GlobalRegistryConfig::load_from(
                            &settings_dir.join("registry.toml"),
                        )
                        .map_err(|_| {
                            SpotWireError::InvalidPayload(
                                "cannot bind stored key to peer; pass --access-file",
                            )
                        })?;
                        cfg.registries
                            .iter()
                            .filter_map(|r| r.spot.as_ref())
                            .find(|s| {
                                s.repo_id.as_deref() == Some(&h.repo_id)
                                    && s.key_ref.as_deref() == Some(&record.key_ref)
                            })
                            .and_then(|s| s.registry.url.clone())
                            .ok_or(SpotWireError::InvalidPayload(
                                "stored key lacks a peer binding; pass --access-file",
                            ))?
                    };
                    verify_key_peer(&url, &peer.id, session, transport)?;
                    SpotKey::from_base64(&record.key_b64.0)?
                }
                _ => {
                    return Err(SpotCatalogError::Io(format!(
                        "encrypted Telegram package (repo_id = {}); import its access file with vibe tg spot import or pass --access-file <path>",
                        h.repo_id
                    )));
                }
            }),
            suite => return Err(SpotWireError::UnsupportedSuite(suite).into()),
        };
        let size = bytes.len();
        let parts = Parts {
            session,
            peer: &peer.id,
            transport,
            header: &h,
            by_index: BTreeMap::from([(h.part_index, bytes)]),
            visited: BTreeSet::from([link.msg_id]),
            downloaded: size,
        }
        .nearby(link.msg_id)?;
        let slices: Vec<_> = parts.iter().map(Vec::as_slice).collect();
        let decoded = decode_document_parts(
            &slices,
            protection,
            Some(&h.repo_id),
            Some(&h.pub_id),
            Some(SpotDocumentKind::Package),
        )?;
        archive_sha256 = super::wire::raw::digest(&decoded.plaintext);
        extract_verified_package(&decoded.plaintext, None, None, None, None)?
    } else if bytes.starts_with(&[0x1f, 0x8b]) {
        if access_file.is_some() {
            return Err(SpotWireError::InvalidPayload(
                "access file supplied for an unencrypted archive",
            )
            .into());
        }
        archive_sha256 = super::wire::raw::digest(&bytes);
        extract_verified_package(&bytes, None, None, None, None)?
    } else if bytes.starts_with(b"PK\x03\x04") {
        if access_file.is_some() {
            return Err(SpotWireError::InvalidPayload(
                "access file supplied for an unencrypted archive",
            )
            .into());
        }
        archive_sha256 = super::wire::raw::digest(&bytes);
        super::wire::extract_verified_zip_package(&bytes)?
    } else {
        return Err(SpotWireError::InvalidPayload("Telegram message document is neither a Spot PNG nor a valid Vibe package archive (.tar.gz/.zip)").into());
    };
    let manifest = Manifest::read(stage.root().join(Manifest::FILENAME))
        .map_err(|_| SpotWireError::InvalidPayload("invalid package manifest"))?;
    Ok(FetchedMessagePackage {
        archive_sha256,
        stage,
        manifest,
        canonical_url: link.canonical_url.clone(),
    })
}

fn verify_key_peer(
    endpoint: &str,
    expected: &PeerId,
    session: &SessionToken,
    transport: &dyn TelegramTransport,
) -> Result<(), SpotCatalogError> {
    use super::{peers::parse_telegram_target, transport::InviteOutcome};
    let observed = match parse_telegram_target(endpoint)? {
        TelegramTarget::PublicUsername(u) => transport.resolve_public_peer(session, &u)?,
        TelegramTarget::PrivateChannelId(id) => transport.resolve_channel_by_id(session, id)?,
        TelegramTarget::PrivateInviteHash(hash) => {
            match transport.check_or_join_invite(session, &hash, false)? {
                InviteOutcome::AlreadyMember(p) => p,
                _ => return Err(SpotWireError::InvalidKey.into()),
            }
        }
        _ => return Err(SpotWireError::InvalidKey.into()),
    };
    if &observed.id != expected {
        return Err(
            SpotWireError::InvalidPayload("access key is not bound to this Telegram chat").into(),
        );
    }
    Ok(())
}
