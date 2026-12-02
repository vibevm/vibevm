//! Connecting a logged-in Telegram account to an existing Spot peer via public
//! username, private invite link, or enrolled peer ID (`PROP-088#UI-CREATE`).
//!
//! Adding/importing NEVER creates a chat, key, or META snapshot.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-CREATE");

use crate::spot::accounts::PinnedAccount;
use crate::spot::transport::{
    InviteOutcome, PeerId, PeerInfo, PeerKind, TelegramError, TelegramTransport,
};

use super::{SpotPeerError, ensure_enrolled_peer};

/// Parsed non-secret/secret Telegram target locator.
#[derive(Clone, PartialEq, Eq)]
pub enum TelegramTarget {
    PublicUsername(String),
    PrivateInviteHash(String),
    KnownPeerId(PeerId),
    PrivateChannelId(i64),
}

impl std::fmt::Debug for TelegramTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PublicUsername(u) => f.debug_tuple("PublicUsername").field(u).finish(),
            Self::PrivateInviteHash(_) => f.write_str("PrivateInviteHash([REDACTED])"),
            Self::PrivateChannelId(id) => f.debug_tuple("PrivateChannelId").field(id).finish(),
            Self::KnownPeerId(id) => f.debug_tuple("KnownPeerId").field(id).finish(),
        }
    }
}

/// Interactive join-consent callback for private invite links.
///
/// ```
/// use vibe_registry::spot::peers::{JoinConsentPrompt, SpotPeerError};
/// use vibe_registry::spot::transport::PeerKind;
///
/// struct AlwaysApprove;
/// impl JoinConsentPrompt for AlwaysApprove {
///     fn confirm_join(&mut self, _title: &str, _kind: PeerKind) -> Result<bool, SpotPeerError> {
///         Ok(true)
///     }
/// }
///
/// let mut prompt = AlwaysApprove;
/// assert!(prompt.confirm_join("demo", PeerKind::PrivateChannel).unwrap());
/// ```
pub trait JoinConsentPrompt {
    fn confirm_join(&mut self, title: &str, kind: PeerKind) -> Result<bool, SpotPeerError>;
}

/// Options governing peer connection.
#[derive(Debug, Clone, Default)]
pub struct PeerConnectOptions {
    pub expected_peer_id: Option<PeerId>,
    pub interactive: bool,
    pub offline: bool,
}

/// Result of connecting to an existing Telegram peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerConnectOutcome {
    Connected { peer: PeerInfo, joined_now: bool },
    PendingApproval,
}

/// Parse a Telegram peer or invite URL without echoing private invite hashes in errors.
pub fn parse_telegram_target(raw: &str) -> Result<TelegramTarget, SpotPeerError> {
    let normalized = crate::spot::normalize_social_spot_url(raw);
    let raw = normalized.as_deref().unwrap_or(raw);
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("https://t.me/+")
        .or_else(|| trimmed.strip_prefix("https://telegram.me/+"))
        .or_else(|| trimmed.strip_prefix("https://t.me/joinchat/"))
        .or_else(|| trimmed.strip_prefix("https://telegram.me/joinchat/"))
        .or_else(|| trimmed.strip_prefix("tg://join?invite="))
    {
        let hash = rest.split(['?', '#', '/']).next().unwrap_or("").trim();
        if hash.is_empty() {
            return Err(SpotPeerError::InvalidTelegramTarget);
        }
        return Ok(TelegramTarget::PrivateInviteHash(hash.to_string()));
    }
    if let Some(rest) = trimmed
        .strip_prefix("https://t.me/")
        .or_else(|| trimmed.strip_prefix("https://telegram.me/"))
        .or_else(|| trimmed.strip_prefix("tg://resolve?domain="))
    {
        if rest.starts_with("c/") {
            return crate::spot::route::channel_id_path(
                rest.split(['?', '#']).next().unwrap_or(rest),
            )
            .map(TelegramTarget::PrivateChannelId)
            .ok_or(SpotPeerError::InvalidTelegramTarget);
        }
        let username = rest
            .split(['?', '#', '/'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('@');
        if username.is_empty()
            || !username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(SpotPeerError::InvalidTelegramTarget);
        }
        return Ok(TelegramTarget::PublicUsername(username.to_string()));
    }
    Err(SpotPeerError::InvalidTelegramTarget)
}

/// Connect `account` to an existing Telegram peer.
///
/// Enforces:
/// - offline refusal with zero transport calls;
/// - no direct 1:1 dialogs;
/// - explicit consent before joining via private invite link;
/// - distinct `PendingApproval`, `ExpiredOrRevoked`, and `JoinCancelled` outcomes;
/// - peer-change detection when `expected_peer_id` is enrolled.
pub fn connect_peer(
    account: &PinnedAccount,
    target: &TelegramTarget,
    opts: &PeerConnectOptions,
    consent: &mut dyn JoinConsentPrompt,
    transport: &dyn TelegramTransport,
) -> Result<PeerConnectOutcome, SpotPeerError> {
    if opts.offline {
        return Err(SpotPeerError::Transport(TelegramError::Offline));
    }
    match target {
        TelegramTarget::PrivateChannelId(id) => {
            let peer = transport
                .resolve_channel_by_id(&account.session, *id)
                .map_err(map_transport_err)?;
            validate_peer(&peer, opts.expected_peer_id.as_ref())?;
            Ok(PeerConnectOutcome::Connected {
                peer,
                joined_now: false,
            })
        }
        TelegramTarget::KnownPeerId(peer_id) => {
            let peer = transport
                .get_peer_info(&account.session, peer_id)
                .map_err(map_transport_err)?;
            validate_peer(&peer, opts.expected_peer_id.as_ref())?;
            Ok(PeerConnectOutcome::Connected {
                peer,
                joined_now: false,
            })
        }
        TelegramTarget::PublicUsername(username) => {
            let peer = transport
                .resolve_public_peer(&account.session, username)
                .map_err(map_transport_err)?;
            validate_peer(&peer, opts.expected_peer_id.as_ref())?;
            Ok(PeerConnectOutcome::Connected {
                peer,
                joined_now: false,
            })
        }
        TelegramTarget::PrivateInviteHash(hash) => {
            match transport
                .check_or_join_invite(&account.session, hash, false)
                .map_err(map_transport_err)?
            {
                InviteOutcome::AlreadyMember(peer) => {
                    validate_peer(&peer, opts.expected_peer_id.as_ref())?;
                    Ok(PeerConnectOutcome::Connected {
                        peer,
                        joined_now: false,
                    })
                }
                InviteOutcome::Joined(peer) => {
                    validate_peer(&peer, opts.expected_peer_id.as_ref())?;
                    Ok(PeerConnectOutcome::Connected {
                        peer,
                        joined_now: true,
                    })
                }
                InviteOutcome::PendingApproval => Ok(PeerConnectOutcome::PendingApproval),
                InviteOutcome::ExpiredOrRevoked => Err(SpotPeerError::InviteExpiredOrRevoked),
                InviteOutcome::NeedsJoinConsent { title, kind } => {
                    if !kind.is_supported_for_spot() {
                        return Err(SpotPeerError::DirectDialogUnsupported);
                    }
                    if !opts.interactive {
                        return Err(SpotPeerError::InviteNeedsConsent { title, kind });
                    }
                    if !consent.confirm_join(&title, kind)? {
                        return Err(SpotPeerError::JoinCancelled);
                    }
                    match transport
                        .check_or_join_invite(&account.session, hash, true)
                        .map_err(map_transport_err)?
                    {
                        InviteOutcome::Joined(peer) => {
                            validate_peer(&peer, opts.expected_peer_id.as_ref())?;
                            Ok(PeerConnectOutcome::Connected {
                                peer,
                                joined_now: true,
                            })
                        }
                        InviteOutcome::AlreadyMember(peer) => {
                            validate_peer(&peer, opts.expected_peer_id.as_ref())?;
                            Ok(PeerConnectOutcome::Connected {
                                peer,
                                joined_now: false,
                            })
                        }
                        InviteOutcome::PendingApproval => Ok(PeerConnectOutcome::PendingApproval),
                        InviteOutcome::ExpiredOrRevoked => {
                            Err(SpotPeerError::InviteExpiredOrRevoked)
                        }
                        InviteOutcome::NeedsJoinConsent { title, kind } => {
                            Err(SpotPeerError::InviteNeedsConsent { title, kind })
                        }
                    }
                }
            }
        }
    }
}

fn map_transport_err(err: TelegramError) -> SpotPeerError {
    match err {
        TelegramError::UnsupportedDirectDialog => SpotPeerError::DirectDialogUnsupported,
        TelegramError::InviteExpiredOrRevoked => SpotPeerError::InviteExpiredOrRevoked,
        TelegramError::PendingApproval => SpotPeerError::InvitePendingApproval,
        other => SpotPeerError::Transport(other),
    }
}

fn validate_peer(peer: &PeerInfo, expected: Option<&PeerId>) -> Result<(), SpotPeerError> {
    if !peer.kind.is_supported_for_spot() {
        return Err(SpotPeerError::DirectDialogUnsupported);
    }
    ensure_enrolled_peer(&peer.id, expected)
}
