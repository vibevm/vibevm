//! Version-one daemon management and write-approval wire types.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT");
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
    EditMessageCaption,
    EditMessageDocument,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_ru: Option<String>,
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
    /// Routing hint only: Auto may use the existing challenge ledger when daemon
    /// PIN policy protects it. Never substitutes for independent PIN-less host approval.
    #[serde(default)]
    pub prefer_inband_confirm: bool,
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
    DownloadMessageThumbnail(SessionToken, PeerId, u64, usize),
    DownloadDocument(SessionToken, PeerId, DocumentId),
    DownloadDocumentLimited(SessionToken, PeerId, DocumentId, usize),
    StartLogin(String),
    CompleteLogin(AuthChallenge, String, Option<String>),
    StartQrLogin,
    PollQrLogin(String),
    CompleteQrLogin2fa(String, String),
    CancelQrLogin(String),
    EditMessageCaption(
        SessionToken,
        PeerId,
        u64,
        String,
        Vec<crate::spot::markdown::TelegramEntity>,
    ),
    EditMessageDocument(SessionToken, PeerId, u64, String, String, String, String),
    SendDocumentWithThumb(
        SessionToken,
        PeerId,
        String,
        String,
        String,
        String,
        Vec<crate::spot::markdown::TelegramEntity>,
        String,
    ),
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
    Rpc { name: String, code: i32 },
    Internal,
}
fn parse_safe_rpc(msg: &str) -> Option<(String, i32)> {
    let rest = msg.strip_prefix("Telegram RPC ")?;
    let (name, tail) = rest.split_once(" (code ")?;
    let code = tail.strip_suffix(')')?.parse::<i32>().ok()?;
    if !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        Some((name.to_owned(), code))
    } else {
        None
    }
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
            E::Internal(msg) => parse_safe_rpc(&msg)
                .map(|(name, code)| Self::Rpc { name, code })
                .unwrap_or(Self::Internal),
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
            E::Rpc { name, code } => Self::Internal(format!("Telegram RPC {name} (code {code})")),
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_envelopes_default_to_host_confirmation_policy() {
        let legacy = serde_json::json!({
            "schema": SCHEMA,
            "token": "synthetic",
            "request": "Status",
            "scope_id": null,
            "approval": null
        });
        let parsed: AuthEnvelope = serde_json::from_value(legacy.clone()).unwrap();
        assert!(!parsed.prefer_inband_confirm);
        assert!(!parsed.report_progress);
        let mut preferred = legacy;
        preferred["prefer_inband_confirm"] = true.into();
        let parsed: AuthEnvelope = serde_json::from_value(preferred).unwrap();
        assert!(parsed.prefer_inband_confirm);
        assert_eq!(
            serde_json::to_value(parsed).unwrap()["prefer_inband_confirm"],
            true
        );
    }
    #[test]
    fn wire_error_preserves_safe_rpc_and_redacts_arbitrary_internal() {
        let rpc = TelegramError::Internal("Telegram RPC USERNAME_OCCUPIED (code 400)".into());
        assert_eq!(
            TelegramError::from(WireError::from(rpc)).to_string(),
            "Telegram transport error: Telegram RPC USERNAME_OCCUPIED (code 400) (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT)"
        );
        let leak = TelegramError::Internal("secret=hunter2".into());
        assert!(
            !TelegramError::from(WireError::from(leak))
                .to_string()
                .contains("hunter2")
        );
    }
}
