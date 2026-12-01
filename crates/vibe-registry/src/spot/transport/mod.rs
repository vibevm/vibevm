//! Narrow synchronous Telegram transport contract and stateful mock server
//! (`PROP-086#SPOT-TRANSPORT`, `PROP-088#TG-MOCK-FIRST`).
//!
//! Spot protocol, catalog, index, history-window, redirect, and recovery logic
//! all sit strictly above this trait; both the stateful mock server and the
//! future live `grammers`/MTProto adapter implement only these Telegram primitives.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT");

mod entities;
pub mod flood;
mod grammers;
mod grammers_cache;
mod transfer;
pub use grammers_cache::{CachedDialogEntry, PeerCacheStorage, PersistentPeerCache};
mod qr;
pub use qr::*;
mod grammers_peers;
mod grammers_session;
mod mock;
mod mock_edit;
mod mock_file;
mod mock_ops;
mod mock_qr;
mod mock_state;
mod thumbnail;

pub use grammers::GrammersTransport;
pub use grammers_session::{
    DEFAULT_TG_API_HASH, DEFAULT_TG_API_ID, DecodedLivePeer, GrammersApiConfig,
    GrammersSessionStore,
};
pub use mock::MockTelegramServer;
pub use mock_file::FileMockTelegramTransport;
pub use mock_state::{FaultKind, FaultRule, InviteState, MockState, PeerRights, RecordedCall};

use std::fmt;

use serde::{Deserialize, Serialize};

pub const DEFAULT_ABOUT_LIMIT: usize = 255;

/// Redacted Telegram session token; formatting never leaks secret material.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionToken(pub String);

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken([REDACTED])")
    }
}

impl fmt::Display for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Redacted login challenge handle.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LoginChallengeId(pub String);

impl fmt::Debug for LoginChallengeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoginChallengeId([REDACTED])")
    }
}

impl fmt::Display for LoginChallengeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Telegram peer kind (`DirectDialog` is explicitly refused for Spot repos).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerKind {
    PublicChannel,
    PrivateChannel,
    Supergroup,
    BasicGroup,
    DirectDialog,
}

impl PeerKind {
    pub const fn is_supported_for_spot(self) -> bool {
        !matches!(self, Self::DirectDialog)
    }

    pub const fn uses_per_account_message_ids(self) -> bool {
        matches!(self, Self::BasicGroup)
    }
}

/// Stable server-side peer identifier (non-secret).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PeerId(pub String);

/// Stable document attachment handle (lossless original file).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentId(pub String);

/// Public identity of an authenticated Telegram user account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,

    pub user_id: String,
    pub display_name: String,
}

/// Server-observed metadata of a Telegram channel or group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub id: PeerId,
    pub kind: PeerKind,
    pub title: String,
    pub about: String,
    pub username: Option<String>,
    pub about_limit: usize,
}

/// Outcome of inspecting or joining a private invite link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InviteOutcome {
    AlreadyMember(PeerInfo),
    Joined(PeerInfo),
    PendingApproval,
    NeedsJoinConsent { title: String, kind: PeerKind },
    ExpiredOrRevoked,
}

/// Metadata of an original file/document attachment on a Telegram message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentMeta {
    pub doc_id: DocumentId,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: usize,
}

/// One Telegram message as observed by the requesting account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramMessage {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<crate::spot::markdown::TelegramEntity>,
    /// Account-local message ID (in `BasicGroup`, differs across user accounts!).
    pub local_msg_id: u64,
    pub date_unix: i64,
    pub text: String,
    pub document: Option<DocumentMeta>,
}

/// One newest-first page of accessible history for a peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryPage {
    pub messages: Vec<TelegramMessage>,
    pub has_more: bool,
}

/// Reference to a newly sent message/document as observed by the sender's account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageRef {
    pub peer_id: PeerId,
    pub local_msg_id: u64,
    pub doc_id: Option<DocumentId>,
}

/// Per-message outcome of a batch deletion request (may be partially refused).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteOutcome {
    pub deleted: Vec<u64>,
    pub refused: Vec<u64>,
}

/// Challenge returned by `start_login`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthChallenge {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_hint: Option<String>,

    pub challenge_id: LoginChallengeId,
    pub requires_2fa: bool,
}

/// Secret-free errors returned by `TelegramTransport` implementations.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT"
)]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TelegramError {
    #[error(
        "Telegram write confirmation denied: {0} (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    WriteConfirmationDenied(String),
    #[error(
        "Telegram session is revoked or invalid (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    SessionRevoked,
    #[error(
        "invalid Telegram login code (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    InvalidCode,
    #[error(
        "Telegram 2FA password required (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    Password2faRequired,
    #[error(
        "invalid Telegram 2FA password (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    InvalidPassword,
    #[error(
        "direct 1:1 Telegram dialogs are not supported as Spot repositories (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-HEAD)"
    )]
    UnsupportedDirectDialog,
    #[error(
        "Telegram denied permission for `{op}` (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RIGHTS)"
    )]
    PermissionDenied { op: &'static str },
    #[error(
        "Telegram peer description exceeds limit ({actual} > {limit} characters; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-HEAD)"
    )]
    AboutTooLong { limit: usize, actual: usize },
    #[error(
        "Telegram target not found (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
    )]
    NotFound,
    #[error(
        "account is not a member of the requested Telegram peer (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
    )]
    NotMember,
    #[error(
        "Telegram invite link is expired or revoked (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-CREATE)"
    )]
    InviteExpiredOrRevoked,
    #[error(
        "Telegram join request is still pending approval (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-CREATE)"
    )]
    PendingApproval,
    #[error(
        "Telegram rate limit: retry after {seconds}s (FLOOD_WAIT) (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
    )]
    FloodWait { seconds: u32 },
    #[error(
        "Telegram request timed out after remote write may have succeeded (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RECOVERY)"
    )]
    TimeoutAfterWrite,
    #[error(
        "Telegram transport disconnected (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
    )]
    Disconnected,
    #[error(
        "Telegram network access is disabled in offline mode (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
    )]
    Offline,
    #[error(
        "Telegram transport error: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
    )]
    Internal(String),
}

/// Narrow Telegram client primitives shared by mock and live `grammers` backends.
///
/// ```
/// use vibe_registry::spot::transport::{MockTelegramServer, TelegramTransport};
///
/// let server = MockTelegramServer::new();
/// server.add_user("u1", "+15550001111", "demo_user", "12345", None).unwrap();
/// let transport: &dyn TelegramTransport = &server;
/// let challenge = transport.start_login("+15550001111").unwrap();
/// let (session, account) = transport.complete_login(&challenge, "12345", None).unwrap();
/// assert_eq!(account.display_name, "demo_user");
/// assert!(transport.check_session(&session).is_ok());
/// ```
pub trait TelegramTransport: Send + Sync {
    /// Optional storage capability for isolated transports; live consumers use the OS store.
    fn account_keyring(
        &self,
        _settings: &std::path::Path,
    ) -> Option<std::sync::Arc<dyn crate::spot::accounts::OsKeyringStore>> {
        None
    }
    fn bind_account_session(
        &self,
        _session: &SessionToken,
        _id: &str,
    ) -> Result<(), TelegramError> {
        Ok(())
    }

    fn start_qr_login(&self) -> Result<(QrLoginChallengeId, QrLoginState), TelegramError> {
        Err(TelegramError::Internal("QR login unavailable".into()))
    }
    fn poll_qr_login(&self, _id: &QrLoginChallengeId) -> Result<QrLoginState, TelegramError> {
        Err(TelegramError::InvalidCode)
    }
    fn complete_qr_login_2fa(
        &self,
        _id: &QrLoginChallengeId,
        _pw: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        Err(TelegramError::InvalidCode)
    }
    fn cancel_qr_login(&self, _id: &QrLoginChallengeId) {}
    fn start_login(&self, phone: &str) -> Result<AuthChallenge, TelegramError>;

    fn complete_login(
        &self,
        challenge: &AuthChallenge,
        code: &str,
        password_2fa: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError>;

    fn check_session(&self, session: &SessionToken) -> Result<AccountInfo, TelegramError>;

    fn revoke_session(&self, session: &SessionToken) -> Result<(), TelegramError>;

    /// Transports without a membership lookup fail closed.
    fn resolve_channel_by_id(
        &self,
        _session: &SessionToken,
        _channel_id: i64,
    ) -> Result<PeerInfo, TelegramError> {
        Err(TelegramError::NotMember)
    }

    fn resolve_public_peer(
        &self,
        session: &SessionToken,
        username: &str,
    ) -> Result<PeerInfo, TelegramError>;

    fn check_or_join_invite(
        &self,
        session: &SessionToken,
        invite_hash: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError>;

    fn create_peer(
        &self,
        session: &SessionToken,
        kind: PeerKind,
        title: &str,
        about: &str,
    ) -> Result<(PeerInfo, String), TelegramError>;

    fn get_peer_info(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<PeerInfo, TelegramError>;

    fn edit_peer_about(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_about: &str,
    ) -> Result<(), TelegramError>;

    fn set_channel_username(
        &self,
        _session: &SessionToken,
        _id: &PeerId,
        _name: &str,
    ) -> Result<PeerInfo, TelegramError> {
        Err(TelegramError::Internal(
            "set_channel_username unsupported".into(),
        ))
    }
    fn edit_peer_title(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_title: &str,
    ) -> Result<(), TelegramError>;

    fn delete_peer(&self, session: &SessionToken, peer_id: &PeerId) -> Result<(), TelegramError>;

    fn send_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
    ) -> Result<MessageRef, TelegramError>;

    #[allow(clippy::too_many_arguments)]
    fn send_document_formatted(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
        _entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<MessageRef, TelegramError> {
        self.send_document(session, peer_id, filename, mime_type, bytes, caption)
    }

    fn edit_message_caption(
        &self,
        _s: &SessionToken,
        _p: &PeerId,
        _id: u64,
        _caption: &str,
        _entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<(), TelegramError> {
        Err(TelegramError::Internal(
            "edit_message_caption unsupported".into(),
        ))
    }
    #[allow(clippy::too_many_arguments)]
    fn edit_message_document(
        &self,
        _s: &SessionToken,
        _p: &PeerId,
        _id: u64,
        _n: &str,
        _m: &str,
        _b: &[u8],
        _c: &str,
    ) -> Result<TelegramMessage, TelegramError> {
        Err(TelegramError::Internal(
            "edit_message_document unsupported".into(),
        ))
    }
    /// Acquire a task-local, peer-bound transport for calculated non-destructive writes.
    /// `None` means this transport has no scope facility (for example a mock). Errors,
    /// including denial, expiry and capacity limits, must never trigger an unscoped retry.
    /// Drop the returned transport at the end of the task. Destructive cleanup must use
    /// the original transport and its independent confirmation policy.
    fn request_write_scope(
        &self,
        _session: &SessionToken,
        _peer: &PeerId,
        _max_writes: usize,
        _ttl_secs: u64,
    ) -> Result<Option<Box<dyn TelegramTransport>>, TelegramError> {
        Ok(None)
    }
    fn acquire_meta_scope(&self, _s: &SessionToken, _p: &PeerId) -> Result<(), TelegramError> {
        Ok(())
    }
    fn release_meta_scope(&self) {}
    #[allow(clippy::too_many_arguments)]
    fn send_document_with_thumb(
        &self,
        s: &SessionToken,
        p: &PeerId,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
        e: &[crate::spot::markdown::TelegramEntity],
        thumb: Option<&[u8]>,
    ) -> Result<MessageRef, TelegramError> {
        if thumb.is_some() {
            return Err(TelegramError::Internal(
                "document thumbnail unsupported".into(),
            ));
        }
        self.send_document_formatted(s, p, n, m, b, c, e)
    }
    fn send_text(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        text: &str,
    ) -> Result<MessageRef, TelegramError>;

    fn get_history_page(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        before_local_id: Option<u64>,
        limit: usize,
    ) -> Result<HistoryPage, TelegramError>;

    fn get_message_by_id(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError>;

    fn download_message_thumbnail(
        &self,
        _session: &SessionToken,
        _peer_id: &PeerId,
        _local_msg_id: u64,
        _max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        Ok(None)
    }

    fn download_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError>;

    /// Hard byte ceiling for sensitive, small metadata attachments.
    fn download_document_limited(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
        limit: usize,
    ) -> Result<Vec<u8>, TelegramError> {
        let bytes = self.download_document(session, peer_id, doc_id)?;
        if bytes.len() > limit {
            return Err(TelegramError::Internal(
                "document exceeds size limit".into(),
            ));
        }
        Ok(bytes)
    }
    fn delete_messages(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError>;
}

pub fn valid_channel_username(name: &str) -> bool {
    (5..=32).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphabetic()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
