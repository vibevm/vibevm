//! Authenticated loopback transport. Never retry a write after an ambiguous network error.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT");
use super::{frame, protocol::*};
use crate::spot::transport::*;
use DaemonRequest as R;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::de::DeserializeOwned;
use std::{
    io::BufReader,
    net::{SocketAddr, TcpStream},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
/// User interaction supplied only by an attended CLI.
/// ```
/// # use vibe_registry::spot::daemon::TtyConfirmHandler;
/// # fn no_terminal() -> Option<std::sync::Arc<dyn TtyConfirmHandler>> {None}
/// assert!(no_terminal().is_none());
/// ```
pub trait TtyConfirmHandler: Send + Sync {
    fn confirm_challenge(
        &self,
        summary: &WriteOpSummary,
        requires_pin: bool,
    ) -> Result<Option<Option<String>>, TelegramError>;
}
pub struct DaemonTelegramTransport {
    backend: Backend,
    handler: Option<Arc<dyn TtyConfirmHandler>>,
    keyring: Option<Arc<dyn crate::spot::accounts::OsKeyringStore>>,
    scope: Mutex<Option<String>>,
    batch_scope: Option<super::batch_scope::BatchScope>,
    prefer_inband_confirm: bool,
}
enum Backend {
    Resident(DaemonStateFile),
    DirectReadOnly(Arc<dyn TelegramTransport>),
}
impl DaemonTelegramTransport {
    pub fn direct_read_only(transport: Arc<dyn TelegramTransport>) -> Self {
        Self {
            backend: Backend::DirectReadOnly(transport),
            handler: None,
            keyring: None,
            scope: Mutex::default(),
            batch_scope: None,
            prefer_inband_confirm: false,
        }
    }
    /// Start only on the first actual online catalog read. Never re-execute an embedding application.
    pub fn open_for_read(settings: &Path) -> Result<Self, TelegramError> {
        if let Ok(c) = Self::connect(settings)
            && c.status().is_ok()
        {
            return Ok(c);
        }
        let exe = std::env::current_exe().map_err(|_| frame::error())?;
        if exe.file_stem() != Some(std::ffi::OsStr::new("vibe")) {
            return Err(TelegramError::Disconnected);
        }
        let status = std::process::Command::new(exe)
            .args(["tg", "daemon", "start"])
            .env("VIBE_SETTINGS", settings)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|_| frame::error())?;
        if !status.success() {
            return Err(TelegramError::Disconnected);
        }
        Self::connect(settings)
    }
    pub fn connect(settings: &Path) -> Result<Self, TelegramError> {
        let root = settings.canonicalize().map_err(|_| frame::error())?;
        let path = root.join("tg/private/daemon.json");
        let meta = std::fs::symlink_metadata(&path).map_err(|_| TelegramError::Disconnected)?;
        if !meta.is_file() || meta.len() > 16384 {
            return Err(frame::error());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err(frame::error());
            }
        }
        #[cfg(windows)]
        let bytes =
            vibe_safefs::windows_private_file::read(&path, 16384).map_err(|_| frame::error())?;
        #[cfg(not(windows))]
        let bytes = std::fs::read(path).map_err(|_| frame::error())?;
        let state: DaemonStateFile = serde_json::from_slice(&bytes).map_err(|_| frame::error())?;
        if state.schema != SCHEMA
            || state.settings_dir != root
            || state.token.len() != 64
            || !state.token.bytes().all(|b| b.is_ascii_hexdigit())
            || state.port == 0
            || state.pid < 2
        {
            return Err(frame::error());
        }
        Ok(Self {
            backend: Backend::Resident(state),
            handler: None,
            keyring: None,
            scope: Mutex::default(),
            batch_scope: None,
            prefer_inband_confirm: false,
        })
    }
    /// Prefer the existing in-band challenge in Auto mode; never grants approval.
    /// The daemon requires its own PIN policy before replacing a host GUI approval.
    /// Embedders should enable this for an active in-TUI handler or an SSH client.
    pub fn with_inband_confirmation(mut self, prefer: bool) -> Self {
        self.prefer_inband_confirm = prefer;
        self
    }
    pub fn with_handler(mut self, h: Arc<dyn TtyConfirmHandler>) -> Self {
        self.handler = Some(h);
        self
    }
    pub fn with_keyring(mut self, k: Arc<dyn crate::spot::accounts::OsKeyringStore>) -> Self {
        self.keyring = Some(k);
        self
    }
    fn exchange(
        &self,
        r: &R,
        scope_id: Option<String>,
        approval: Option<ChallengeApproval>,
    ) -> Result<DaemonResponse, TelegramError> {
        let Backend::Resident(state) = &self.backend else {
            return Err(frame::error());
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], state.port));
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(1))
            .map_err(|_| TelegramError::Disconnected)?;
        let timeout = Some(if matches!(r, R::Status | R::Shutdown) {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(120)
        });
        stream
            .set_read_timeout(timeout)
            .map_err(|_| frame::error())?;
        stream
            .set_write_timeout(timeout)
            .map_err(|_| frame::error())?;
        let mut reader = BufReader::new(stream.try_clone().map_err(|_| frame::error())?);
        let nonce = frame::random::<32>()?;
        frame::write(&mut stream, &nonce)?;
        let (challenge, proof): (String, Vec<u8>) = frame::read(&mut reader, 512)?;
        if challenge.len() != 64 || !challenge.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(frame::error());
        }
        let transcript = format!("{nonce}:{challenge}");
        frame::verify(&state.token, &format!("server:{transcript}"), &proof)?;
        frame::write(
            &mut stream,
            &frame::proof(&state.token, &format!("client:{transcript}")),
        )?;
        frame::write(
            &mut stream,
            &AuthEnvelope {
                prefer_inband_confirm: self.prefer_inband_confirm,
                report_progress: crate::spot::progress::enabled(),
                schema: SCHEMA,
                token: state.token.clone(),
                request: r.clone(),
                scope_id,
                approval,
            },
        )?;
        loop {
            // Once dispatched, even a truncated frame or clean socket EOF can mean the
            // edit took effect. Do not treat a missing terminal reply as a refusal.
            let response = frame::read(&mut reader, MAX_FRAME_BYTES).map_err(|e| {
                if matches!(r, R::EditMessageDocument(..) | R::EditMessageCaption(..)) {
                    TelegramError::TimeoutAfterWrite
                } else {
                    e
                }
            })?;
            match response {
                DaemonResponse::Progress { message, .. } => crate::spot::progress::emit(message),
                terminal => return Ok(terminal),
            }
        }
    }
    fn call<T: DeserializeOwned>(&self, r: R) -> Result<T, TelegramError> {
        if let Some(batch) = &self.batch_scope {
            batch.validate(&r)?;
        }
        if let Backend::DirectReadOnly(t) = &self.backend {
            if super::rpc::write_target(&r).is_some() {
                return Err(TelegramError::WriteConfirmationDenied(
                    "direct live access is read-only; use the guarded resident daemon".into(),
                ));
            }
            let value = if let R::BindAccountSession(s, id) = r {
                t.bind_account_session(&s, &id)?;
                serde_json::Value::Null
            } else {
                super::rpc::dispatch(t.as_ref(), r)?
            };
            return serde_json::from_value(value).map_err(|_| frame::error());
        }
        let scope = self.scope.lock().map_err(|_| frame::error())?.clone();
        let mut response = self.exchange(&r, scope.clone(), None)?;
        if let DaemonResponse::NeedsTtyConfirmation {
            challenge_id,
            summary,
            requires_pin,
        } = response
        {
            // A scoped child never renews approval or falls back to individual prompts.
            if self.batch_scope.is_some() {
                return Err(denied());
            }
            let pin = self
                .handler
                .as_ref()
                .ok_or_else(denied)?
                .confirm_challenge(&summary, requires_pin)?
                .ok_or_else(denied)?;
            response = self.exchange(&r, scope, Some(ChallengeApproval { challenge_id, pin }))?;
        }
        match response {
            DaemonResponse::Ok(v) => serde_json::from_value(v).map_err(|_| frame::error()),
            DaemonResponse::Error(e) => Err(e.into()),
            _ => Err(denied()),
        }
    }
    pub fn status(&self) -> Result<DaemonStatus, TelegramError> {
        self.call(R::Status)
    }
    pub fn shutdown_daemon(&self) -> Result<(), TelegramError> {
        self.call(R::Shutdown)
    }
    pub fn begin_write_scope(
        &self,
        session: &SessionToken,
        peer: Option<PeerId>,
        max_writes: u8,
        ttl_secs: u64,
        allow_create: bool,
    ) -> Result<(), TelegramError> {
        let id = self.call(R::RequestWriteScope {
            session: session.clone(),
            peer,
            max_writes,
            ttl_secs,
            allow_create,
        })?;
        *self.scope.lock().map_err(|_| frame::error())? = Some(id);
        Ok(())
    }
    pub fn end_write_scope(&self) {
        if let Ok(mut s) = self.scope.lock() {
            s.take();
        }
    }
}
fn denied() -> TelegramError {
    TelegramError::WriteConfirmationDenied("interactive confirmation required".into())
}
impl TelegramTransport for DaemonTelegramTransport {
    fn account_keyring(&self, _: &Path) -> Option<Arc<dyn crate::spot::accounts::OsKeyringStore>> {
        self.keyring.clone()
    }
    fn bind_account_session(&self, s: &SessionToken, id: &str) -> Result<(), TelegramError> {
        self.call(R::BindAccountSession(s.clone(), id.into()))
    }
    fn start_login(&self, p: &str) -> Result<AuthChallenge, TelegramError> {
        self.call(R::StartLogin(p.into()))
    }
    fn complete_login(
        &self,
        c: &AuthChallenge,
        k: &str,
        p: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.call(R::CompleteLogin(c.clone(), k.into(), p.map(str::to_owned)))
    }
    fn start_qr_login(&self) -> Result<(QrLoginChallengeId, QrLoginState), TelegramError> {
        let (id, state): (String, QrWire) = self.call(R::StartQrLogin)?;
        Ok((QrLoginChallengeId(id), state.into()))
    }
    fn poll_qr_login(&self, id: &QrLoginChallengeId) -> Result<QrLoginState, TelegramError> {
        self.call::<QrWire>(R::PollQrLogin(id.0.clone()))
            .map(Into::into)
    }
    fn complete_qr_login_2fa(
        &self,
        id: &QrLoginChallengeId,
        p: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.call(R::CompleteQrLogin2fa(id.0.clone(), p.into()))
    }
    fn cancel_qr_login(&self, id: &QrLoginChallengeId) {
        let _: Result<(), _> = self.call(R::CancelQrLogin(id.0.clone()));
    }
    fn check_session(&self, s: &SessionToken) -> Result<AccountInfo, TelegramError> {
        self.call(R::CheckSession(s.clone()))
    }
    fn resolve_public_peer(&self, s: &SessionToken, u: &str) -> Result<PeerInfo, TelegramError> {
        self.call(R::ResolvePublicPeer(s.clone(), u.into()))
    }
    fn resolve_channel_by_id(&self, s: &SessionToken, id: i64) -> Result<PeerInfo, TelegramError> {
        self.call(R::ResolveChannelById(s.clone(), id))
    }
    fn check_or_join_invite(
        &self,
        s: &SessionToken,
        h: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        self.call(if join {
            R::JoinInvite(s.clone(), h.into())
        } else {
            R::CheckInvite(s.clone(), h.into())
        })
    }
    fn create_peer(
        &self,
        s: &SessionToken,
        k: PeerKind,
        n: &str,
        a: &str,
    ) -> Result<(PeerInfo, String), TelegramError> {
        self.call(R::CreatePeer(s.clone(), k, n.into(), a.into()))
    }
    fn get_peer_info(&self, s: &SessionToken, p: &PeerId) -> Result<PeerInfo, TelegramError> {
        self.call(R::GetPeerInfo(s.clone(), p.clone()))
    }
    fn edit_peer_about(&self, s: &SessionToken, p: &PeerId, v: &str) -> Result<(), TelegramError> {
        self.call(R::EditPeerAbout(s.clone(), p.clone(), v.into()))
    }
    fn edit_peer_title(&self, s: &SessionToken, p: &PeerId, v: &str) -> Result<(), TelegramError> {
        self.call(R::EditPeerTitle(s.clone(), p.clone(), v.into()))
    }
    fn set_channel_username(
        &self,
        s: &SessionToken,
        p: &PeerId,
        v: &str,
    ) -> Result<PeerInfo, TelegramError> {
        self.call(R::SetChannelUsername(s.clone(), p.clone(), v.into()))
    }
    fn delete_peer(&self, s: &SessionToken, p: &PeerId) -> Result<(), TelegramError> {
        self.call(R::DeletePeer(s.clone(), p.clone()))
    }
    fn revoke_session(&self, s: &SessionToken) -> Result<(), TelegramError> {
        self.call(R::RevokeSession(s.clone()))
    }
    fn send_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.call(R::SendDocument(
            s.clone(),
            p.clone(),
            n.into(),
            m.into(),
            STANDARD.encode(b),
            c.into(),
        ))
    }
    #[allow(clippy::too_many_arguments)]
    fn send_document_formatted(
        &self,
        s: &SessionToken,
        p: &PeerId,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<MessageRef, TelegramError> {
        if entities.is_empty() {
            return self.send_document(s, p, n, m, b, c);
        }
        self.call(R::SendDocumentFormatted(
            s.clone(),
            p.clone(),
            n.into(),
            m.into(),
            STANDARD.encode(b),
            c.into(),
            entities.to_vec(),
        ))
    }
    fn request_write_scope(
        &self,
        session: &SessionToken,
        peer: &PeerId,
        max_writes: usize,
        ttl_secs: u64,
    ) -> Result<Option<Box<dyn TelegramTransport>>, TelegramError> {
        let max_writes = super::batch_scope::BatchScope::validate_limits(max_writes, ttl_secs)?;
        let Backend::Resident(state) = &self.backend else {
            return Err(denied());
        };
        let child = Self {
            backend: Backend::Resident(state.clone()),
            handler: self.handler.clone(),
            keyring: self.keyring.clone(),
            scope: Mutex::default(),
            batch_scope: None,
            prefer_inband_confirm: self.prefer_inband_confirm,
        };
        if self.batch_scope.is_some() {
            return Err(denied());
        }
        child.begin_write_scope(session, Some(peer.clone()), max_writes, ttl_secs, false)?;
        Ok(Some(Box::new(Self {
            batch_scope: Some(super::batch_scope::BatchScope::new(session, peer)),
            ..child
        })))
    }
    fn acquire_meta_scope(&self, s: &SessionToken, p: &PeerId) -> Result<(), TelegramError> {
        if let Some(batch) = &self.batch_scope {
            return batch.validate_target(s, p);
        }
        self.begin_write_scope(s, Some(p.clone()), 3, 60, false)
    }
    fn release_meta_scope(&self) {
        if self.batch_scope.is_none() {
            self.end_write_scope()
        }
    }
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
        let Some(h) = thumb else {
            return self.send_document_formatted(s, p, n, m, b, c, e);
        };
        if h.len() > crate::spot::wire::image_convert::MAX_THUMB {
            return Err(frame::error());
        }
        self.call(R::SendDocumentWithThumb(
            s.clone(),
            p.clone(),
            n.into(),
            m.into(),
            STANDARD.encode(b),
            c.into(),
            e.into(),
            STANDARD.encode(h),
        ))
    }
    fn edit_message_caption(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<(), TelegramError> {
        self.call(R::EditMessageCaption(
            s.clone(),
            p.clone(),
            id,
            caption.into(),
            entities.to_vec(),
        ))
    }
    #[allow(clippy::too_many_arguments)]
    fn edit_message_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
    ) -> Result<TelegramMessage, TelegramError> {
        self.call(R::EditMessageDocument(
            s.clone(),
            p.clone(),
            id,
            n.into(),
            m.into(),
            STANDARD.encode(b),
            c.into(),
        ))
    }
    fn send_text(
        &self,
        s: &SessionToken,
        p: &PeerId,
        v: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.call(R::SendText(s.clone(), p.clone(), v.into()))
    }
    fn get_history_page(
        &self,
        s: &SessionToken,
        p: &PeerId,
        b: Option<u64>,
        l: usize,
    ) -> Result<HistoryPage, TelegramError> {
        self.call(R::GetHistoryPage(s.clone(), p.clone(), b, l))
    }
    fn get_message_by_id(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError> {
        self.call(R::GetMessageById(s.clone(), p.clone(), id))
    }
    fn download_message_thumbnail(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        let encoded: Option<String> =
            self.call(R::DownloadMessageThumbnail(s.clone(), p.clone(), id, limit))?;
        encoded
            .map(|s| {
                STANDARD
                    .decode(s)
                    .map_err(|_| TelegramError::Internal("invalid thumbnail".into()))
            })
            .transpose()
    }
    fn download_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        d: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError> {
        STANDARD
            .decode(self.call::<String>(R::DownloadDocument(s.clone(), p.clone(), d.clone()))?)
            .map_err(|_| frame::error())
    }
    fn download_document_limited(
        &self,
        s: &SessionToken,
        p: &PeerId,
        d: &DocumentId,
        l: usize,
    ) -> Result<Vec<u8>, TelegramError> {
        STANDARD
            .decode(self.call::<String>(R::DownloadDocumentLimited(
                s.clone(),
                p.clone(),
                d.clone(),
                l,
            ))?)
            .map_err(|_| frame::error())
    }
    fn delete_messages(
        &self,
        s: &SessionToken,
        p: &PeerId,
        ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError> {
        self.call(R::DeleteMessages(s.clone(), p.clone(), ids.into()))
    }
}
