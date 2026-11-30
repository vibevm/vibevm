//! Version-one daemon management and write-approval wire types.
use serde::{Deserialize, Serialize};
use std::{fmt, path::PathBuf};

pub const SCHEMA: u32 = 1;
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmMode {
    Auto,
    Gui,
    Tty,
    DenyAll,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct DaemonStateFile {
    pub schema: u32,
    pub pid: u32,
    pub port: u16,
    pub token: String,
    pub settings_dir: PathBuf,
    pub started_unix: i64,
    pub confirm_mode: ConfirmMode,
    pub version: String,
}
impl fmt::Debug for DaemonStateFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DaemonStateFile")
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("token", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}
impl fmt::Display for DaemonStateFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub pid: u32,
    pub port: u16,
    pub uptime_secs: u64,
    pub active_sessions: usize,
    pub reads_served: u64,
    pub writes_approved: u64,
    pub writes_denied: u64,
    pub confirm_mode: ConfirmMode,
    pub version: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteOpKind {
    SendDocument,
    SendText,
    EditPeerAbout,
    EditPeerTitle,
    SetChannelUsername,
    CreatePeer,
    JoinInvite,
    DeletePeer,
    DeleteMessages,
    RevokeSession,
}
impl WriteOpKind {
    pub fn destructive(self) -> bool {
        matches!(
            self,
            Self::DeletePeer | Self::DeleteMessages | Self::RevokeSession
        )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WriteOpSummary {
    pub kind: WriteOpKind,
    pub account_id: Option<String>,
    pub account_alias: Option<String>,
    pub peer_label: String,
    pub detail: String,
}
/// Approval data is secret even if the optional PIN is absent.
#[derive(Serialize, Deserialize)]
pub struct ChallengeApproval {
    pub challenge_id: String,
    pub pin: Option<String>,
}
impl fmt::Debug for ChallengeApproval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChallengeApproval([REDACTED])")
    }
}

use crate::spot::transport::*;
#[derive(Serialize, Deserialize)]
pub struct AuthEnvelope {
    #[serde(default)]
    pub report_progress: bool,
    pub schema: u32,
    pub token: String,
    pub request: DaemonRequest,
    pub scope_id: Option<String>,
    pub approval: Option<ChallengeApproval>,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum DaemonRequest {
    Status,
    Shutdown,
    CheckSession(SessionToken),
    BindAccountSession(SessionToken, String),
    ResolvePublicPeer(SessionToken, String),
    ResolveChannelById(SessionToken, i64),
    CheckInvite(SessionToken, String),
    GetPeerInfo(SessionToken, PeerId),
    GetHistoryPage(SessionToken, PeerId, Option<u64>, usize),
    GetMessageById(SessionToken, PeerId, u64),
    DownloadDocument(SessionToken, PeerId, DocumentId),
    DownloadDocumentLimited(SessionToken, PeerId, DocumentId, usize),
    StartLogin(String),
    CompleteLogin(AuthChallenge, String, Option<String>),
    StartQrLogin,
    PollQrLogin(String),
    CompleteQrLogin2fa(String, String),
    CancelQrLogin(String),
    SendDocumentFormatted(
        SessionToken,
        PeerId,
        String,
        String,
        String,
        String,
        Vec<crate::spot::markdown::TelegramEntity>,
    ),
    SendDocument(SessionToken, PeerId, String, String, String, String),
    SendText(SessionToken, PeerId, String),
    EditPeerAbout(SessionToken, PeerId, String),
    EditPeerTitle(SessionToken, PeerId, String),
    SetChannelUsername(SessionToken, PeerId, String),
    CreatePeer(SessionToken, PeerKind, String, String),
    JoinInvite(SessionToken, String),
    DeleteMessages(SessionToken, PeerId, Vec<u64>),
    DeletePeer(SessionToken, PeerId),
    RevokeSession(SessionToken),
    RequestWriteScope {
        session: SessionToken,
        peer: Option<PeerId>,
        allow_create: bool,
        max_writes: u8,
        ttl_secs: u64,
    },
}
#[derive(Serialize, Deserialize)]
pub enum DaemonResponse {
    Progress {
        message: crate::spot::progress::Phase,
        verbose: bool,
    },
    Ok(serde_json::Value),
    NeedsTtyConfirmation {
        challenge_id: String,
        summary: WriteOpSummary,
        requires_pin: bool,
    },
    Error(WireError),
}
#[derive(Serialize, Deserialize)]
pub enum WireError {
    Denied,
    SessionRevoked,
    InvalidCode,
    Password2faRequired,
    InvalidPassword,
    NotFound,
    NotMember,
    PendingApproval,
    InviteExpiredOrRevoked,
    PermissionDenied,
    FloodWait(u32),
    TimeoutAfterWrite,
    Offline,
    Disconnected,
    UnsupportedDirectDialog,
    AboutTooLong(usize, usize),
    Internal,
}
impl From<TelegramError> for WireError {
    fn from(e: TelegramError) -> Self {
        use TelegramError as E;
        match e {
            E::WriteConfirmationDenied(_) => Self::Denied,
            E::SessionRevoked => Self::SessionRevoked,
            E::InvalidCode => Self::InvalidCode,
            E::Password2faRequired => Self::Password2faRequired,
            E::InvalidPassword => Self::InvalidPassword,
            E::NotFound => Self::NotFound,
            E::NotMember => Self::NotMember,
            E::PendingApproval => Self::PendingApproval,
            E::InviteExpiredOrRevoked => Self::InviteExpiredOrRevoked,
            E::PermissionDenied { .. } => Self::PermissionDenied,
            E::FloodWait { seconds } => Self::FloodWait(seconds),
            E::TimeoutAfterWrite => Self::TimeoutAfterWrite,
            E::Offline => Self::Offline,
            E::Disconnected => Self::Disconnected,
            E::UnsupportedDirectDialog => Self::UnsupportedDirectDialog,
            E::AboutTooLong { limit, actual } => Self::AboutTooLong(limit, actual),
            E::Internal(_) => Self::Internal,
        }
    }
}
impl From<WireError> for TelegramError {
    fn from(e: WireError) -> Self {
        use WireError as E;
        match e {
            E::Denied => Self::WriteConfirmationDenied("operation not authorized".into()),
            E::SessionRevoked => Self::SessionRevoked,
            E::InvalidCode => Self::InvalidCode,
            E::Password2faRequired => Self::Password2faRequired,
            E::InvalidPassword => Self::InvalidPassword,
            E::NotFound => Self::NotFound,
            E::NotMember => Self::NotMember,
            E::PendingApproval => Self::PendingApproval,
            E::InviteExpiredOrRevoked => Self::InviteExpiredOrRevoked,
            E::PermissionDenied => Self::PermissionDenied {
                op: "daemon request",
            },
            E::FloodWait(seconds) => Self::FloodWait { seconds },
            E::TimeoutAfterWrite => Self::TimeoutAfterWrite,
            E::Offline => Self::Offline,
            E::Disconnected => Self::Disconnected,
            E::UnsupportedDirectDialog => Self::UnsupportedDirectDialog,
            E::AboutTooLong(limit, actual) => Self::AboutTooLong { limit, actual },
            E::Internal => Self::Internal("daemon request failed".into()),
        }
    }
}
#[derive(Serialize, Deserialize)]
pub(super) enum QrWire {
    Waiting(String, i64),
    Password,
    Authorized(SessionToken, AccountInfo),
}
impl From<QrLoginState> for QrWire {
    fn from(s: QrLoginState) -> Self {
        match s {
            QrLoginState::Waiting(t) => Self::Waiting(t.token_b64url, t.expires_unix),
            QrLoginState::Password2faRequired => Self::Password,
            QrLoginState::Authorized { session, info } => Self::Authorized(session, info),
        }
    }
}
impl From<QrWire> for QrLoginState {
    fn from(s: QrWire) -> Self {
        match s {
            QrWire::Waiting(token_b64url, expires_unix) => Self::Waiting(QrLoginToken {
                token_b64url,
                expires_unix,
            }),
            QrWire::Password => Self::Password2faRequired,
            QrWire::Authorized(session, info) => Self::Authorized { session, info },
        }
    }
}
