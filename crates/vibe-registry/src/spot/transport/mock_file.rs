//! Cross-process file-backed stateful mock Telegram transport for CLI/TUI tests.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-MOCK-FIRST");

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    AccountInfo, AuthChallenge, DeleteOutcome, DocumentId, HistoryPage, InviteOutcome, MessageRef,
    MockState, PeerId, PeerInfo, PeerKind, SessionToken, TelegramError, TelegramMessage,
    TelegramTransport,
};

/// File-backed `MockState` transport allowing multiple OS processes (`vibe` CLI runs)
/// to share one deterministic stateful mock Telegram server without opening a socket.
#[derive(Clone, Debug)]
pub struct FileMockTelegramTransport {
    state_path: PathBuf,
    direct_progress: bool,
}

struct LockGuard(PathBuf);

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl FileMockTelegramTransport {
    pub fn new(state_path: impl Into<PathBuf>) -> Self {
        Self {
            state_path: state_path.into(),
            direct_progress: false,
        }
    }

    pub fn with_direct_progress(mut self) -> Self {
        self.direct_progress = true;
        self
    }
    pub fn path(&self) -> &Path {
        &self.state_path
    }

    pub fn init_state(&self, state: &MockState) -> Result<(), TelegramError> {
        self.transact(|slot| {
            *slot = state.clone();
            Ok(())
        })
    }

    pub fn with_state<T>(&self, f: impl FnOnce(&mut MockState) -> T) -> Result<T, TelegramError> {
        self.transact(|slot| Ok(f(slot)))
    }

    fn acquire_lock(&self) -> Result<LockGuard, TelegramError> {
        let parent = self.state_path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|e| TelegramError::Internal(format!("creating mock dir: {e}")))?;
        let lock_path = self.state_path.with_extension("lock");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(_) => return Ok(LockGuard(lock_path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if Instant::now() >= deadline {
                        return Err(TelegramError::Internal("mock state lock timeout".into()));
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(e) => {
                    return Err(TelegramError::Internal(format!("mock state lock: {e}")));
                }
            }
        }
    }

    fn transact<T>(
        &self,
        f: impl FnOnce(&mut MockState) -> Result<T, TelegramError>,
    ) -> Result<T, TelegramError> {
        let _guard = self.acquire_lock()?;
        let mut state = if self.state_path.is_file() {
            let bytes = fs::read(&self.state_path)
                .map_err(|e| TelegramError::Internal(format!("reading mock state: {e}")))?;
            serde_json::from_slice(&bytes)
                .map_err(|e| TelegramError::Internal(format!("parsing mock state: {e}")))?
        } else {
            MockState::new()
        };
        let outcome = f(&mut state);
        // Always persist state (even on TimeoutAfterWrite, where the server DID mutate state!).
        let serialized = serde_json::to_vec(&state)
            .map_err(|e| TelegramError::Internal(format!("serializing mock state: {e}")))?;
        let tmp = self
            .state_path
            .with_extension(format!("tmp.{}", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
            .map_err(|e| TelegramError::Internal(format!("writing mock temp: {e}")))?;
        file.write_all(&serialized)
            .map_err(|e| TelegramError::Internal(format!("flushing mock temp: {e}")))?;
        drop(file);
        fs::rename(&tmp, &self.state_path)
            .map_err(|e| TelegramError::Internal(format!("committing mock state: {e}")))?;
        outcome
    }
}

impl TelegramTransport for FileMockTelegramTransport {
    fn account_keyring(
        &self,
        _settings: &std::path::Path,
    ) -> Option<std::sync::Arc<dyn crate::spot::accounts::OsKeyringStore>> {
        Some(std::sync::Arc::new(
            crate::spot::accounts::FileMockOsKeyring::beside_mock_state(&self.state_path),
        ))
    }
    fn start_qr_login(
        &self,
    ) -> Result<(super::QrLoginChallengeId, super::QrLoginState), TelegramError> {
        self.with_state(|s| s.qr_start())?
    }
    fn poll_qr_login(
        &self,
        id: &super::QrLoginChallengeId,
    ) -> Result<super::QrLoginState, TelegramError> {
        self.with_state(|s| s.qr_poll(id))?
    }
    fn complete_qr_login_2fa(
        &self,
        id: &super::QrLoginChallengeId,
        pw: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.with_state(|s| s.qr_password(id, pw))?
    }
    fn cancel_qr_login(&self, id: &super::QrLoginChallengeId) {
        let _ = self.with_state(|s| s.qr_cancel(id));
    }
    fn start_login(&self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        self.transact(|s| s.op_start_login(phone))
    }

    fn complete_login(
        &self,
        challenge: &AuthChallenge,
        code: &str,
        password_2fa: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.transact(|s| s.op_complete_login(challenge, code, password_2fa))
    }

    fn check_session(&self, session: &SessionToken) -> Result<AccountInfo, TelegramError> {
        self.transact(|s| s.op_check_session(session))
    }

    fn revoke_session(&self, session: &SessionToken) -> Result<(), TelegramError> {
        self.transact(|s| s.op_revoke_session(session))
    }

    fn resolve_channel_by_id(
        &self,
        session: &SessionToken,
        channel_id: i64,
    ) -> Result<PeerInfo, TelegramError> {
        self.transact(|s| s.op_resolve_channel_by_id(session, channel_id))
    }

    fn resolve_public_peer(
        &self,
        session: &SessionToken,
        username: &str,
    ) -> Result<PeerInfo, TelegramError> {
        self.transact(|s| s.op_resolve_public_peer(session, username))
    }

    fn check_or_join_invite(
        &self,
        session: &SessionToken,
        invite_hash: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        self.transact(|s| s.op_check_or_join_invite(session, invite_hash, join))
    }

    fn create_peer(
        &self,
        session: &SessionToken,
        kind: PeerKind,
        title: &str,
        about: &str,
    ) -> Result<(PeerInfo, String), TelegramError> {
        self.transact(|s| s.op_create_peer(session, kind, title, about))
    }

    fn get_peer_info(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<PeerInfo, TelegramError> {
        self.transact(|s| s.op_get_peer_info(session, peer_id))
    }

    fn edit_peer_about(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_about: &str,
    ) -> Result<(), TelegramError> {
        super::flood::retry_flood_wait(
            || self.transact(|s| s.op_edit_peer_about(session, peer_id, new_about)),
            std::thread::sleep,
        )
    }

    fn set_channel_username(
        &self,
        s: &SessionToken,
        id: &PeerId,
        name: &str,
    ) -> Result<PeerInfo, TelegramError> {
        self.transact(|st| st.set_username(s, id, name))
    }
    fn edit_peer_title(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_title: &str,
    ) -> Result<(), TelegramError> {
        self.transact(|s| s.op_edit_peer_title(session, peer_id, new_title))
    }

    fn delete_peer(&self, session: &SessionToken, peer_id: &PeerId) -> Result<(), TelegramError> {
        self.transact(|s| s.op_delete_peer(session, peer_id))
    }

    fn send_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.send_document_formatted(session, peer_id, filename, mime_type, bytes, caption, &[])
    }
    #[allow(clippy::too_many_arguments)]
    fn send_document_formatted(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<MessageRef, TelegramError> {
        self.send_document_with_thumb(
            session, peer_id, filename, mime_type, bytes, caption, entities, None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn send_document_with_thumb(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
        thumb: Option<&[u8]>,
    ) -> Result<MessageRef, TelegramError> {
        self.transact(|s| {
            s.op_send_message(
                session,
                peer_id,
                caption,
                Some((filename, mime_type, bytes)),
                entities,
                thumb,
            )
        })
    }

    fn edit_message_caption(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<(), TelegramError> {
        self.transact(|state| state.edit_caption(s, p, id, caption, entities))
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
        self.transact(|st| st.edit_doc(s, p, id, n, m, b, c))
    }
    fn send_text(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        text: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.transact(|s| s.op_send_message(session, peer_id, text, None, &[], None))
    }

    fn get_history_page(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        before_local_id: Option<u64>,
        limit: usize,
    ) -> Result<HistoryPage, TelegramError> {
        self.transact(|s| s.op_get_history_page(session, peer_id, before_local_id, limit))
    }

    fn get_message_by_id(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError> {
        if self.direct_progress {
            crate::spot::progress::emit(crate::spot::progress::Phase::RpcGetMessage(local_msg_id));
        }
        self.transact(|s| s.op_get_message_by_id(session, peer_id, local_msg_id))
    }

    fn download_message_thumbnail(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        self.transact(|s| s.op_thumbnail(session, peer_id, local_msg_id, max_bytes))
    }
    fn download_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError> {
        let data = self.transact(|s| s.op_download_document(session, peer_id, doc_id))?;
        if self.direct_progress {
            crate::spot::progress::emit(crate::spot::progress::Phase::RpcDownloadDoc {
                bytes: data.len() as u64,
            });
        }
        Ok(data)
    }

    fn delete_messages(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError> {
        self.transact(|s| s.op_delete_messages(session, peer_id, local_msg_ids))
    }
}
